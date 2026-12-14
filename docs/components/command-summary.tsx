import Link from 'next/link';
import summaries from '@/content/command-summaries.json';

type Command = keyof typeof summaries;

/** The guides and the options pages share the same summary. No client JS required. */
export function CommandSummary({ command }: { command: Command }) {
  const { scope, steps, writes, godot, config, flags } = summaries[command];

  return (
    <figure className="not-prose my-6 rounded-lg border bg-fd-card text-sm leading-relaxed [overflow-wrap:anywhere]">
      <figcaption className="border-b px-4 py-2 font-semibold">
        <code>gdsuite {command}</code>
      </figcaption>
      <dl className="grid gap-x-4 gap-y-1 px-4 py-3 sm:grid-cols-[auto_1fr] sm:gap-y-2 [&>dt]:font-semibold [&>dd]:mb-2 sm:[&>dd]:mb-0">
        <dt>Scope</dt>
        <dd>{scope}</dd>
        <dt>Steps</dt>
        <dd>
          {Array.isArray(steps) ? (
            <>By default, <code>{steps.join(', ')}</code>. Stop at the first failure.</>
          ) : steps}
        </dd>
        <dt>Writes</dt>
        <dd>{writes}</dd>
        <dt>Godot</dt>
        <dd>{godot || 'Not required.'}</dd>
        <dt>
          <Link className="underline underline-offset-2" href="/reference/gdsuite-toml">
            gdsuite.toml
          </Link>
        </dt>
        <dd>
          <ul className="flex flex-wrap gap-x-3">
            {config.map(key => (
              <li key={key}><code>{key.includes('.') ? key : `[${key}]`}</code></li>
            ))}
          </ul>
        </dd>
        <dt>Common flags</dt>
        <dd>
          <ul className="space-y-1">
            {Object.entries(flags).map(([flag, description]) => (
              <li key={flag}><code className="font-semibold">{flag}</code> {description}</li>
            ))}
          </ul>
        </dd>
      </dl>
    </figure>
  );
}
