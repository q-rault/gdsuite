'use client';

import { useState } from 'react';
import { playgroundUrl } from './playground';
import { filterDiagnostics, type Diagnostic } from '@/lib/docs/diagnostics';

const base = process.env.NEXT_PUBLIC_BASE_PATH ?? '';

export function DiagnosticSearch({ items }: { items: Diagnostic[] }) {
  const [query, search] = useState('');
  const [group, select] = useState('All');
  const [fix, setFix] = useState(false);
  const { matches, visible } = filterDiagnostics(items, query, group, fix);
  const groups = ['All', ...new Set(items.map(item => item.group))];
  return <div className="not-prose space-y-4">
    <div role="search" className="space-y-3 rounded-xl border bg-fd-card p-4">
      <label className="block text-sm font-medium">
        Search diagnostics
        <input type="search" value={query} onChange={event => search(event.target.value)}
          placeholder="Try unused_variable, cycle or duplicated-load"
          className="mt-2 block w-full rounded-lg border bg-fd-background px-3 py-2 font-normal" />
      </label>
      <div className="flex flex-wrap items-center gap-2 text-sm">
        {groups.map(name => <button key={name} type="button" aria-pressed={name === group}
          className="cursor-pointer rounded-full border px-3 py-1 hover:border-fd-primary aria-pressed:bg-fd-primary aria-pressed:text-fd-primary-foreground"
          onClick={() => select(name)}>
          {name} {matches.filter(item => name === 'All' || item.group === name).length}
        </button>)}
        <label className="flex items-center gap-2 px-1">
          <input type="checkbox" checked={fix} onChange={event => setFix(event.target.checked)} />
          Auto-fix
        </label>
      </div>
      <div className="flex justify-between text-sm">
        <span role="status">{visible.length} of {items.length} diagnostics</span>
        <button type="button" className="cursor-pointer underline" onClick={() => {
          search(''); select('All'); setFix(false);
        }}>Clear filters</button>
      </div>
    </div>
    {!visible.length && <p>No matches. Try a shorter code or clear the filters.</p>}
    {visible.map(item => <article key={item.id} id={item.id}
      className="scroll-mt-24 space-y-2 rounded-xl border p-4 text-sm target:border-fd-primary">
      <div className="flex flex-wrap items-center gap-2">
        <a className="break-all font-mono font-semibold hover:underline" href={'#' + item.id}>{item.id}</a>
        <span className="rounded bg-fd-muted px-2 py-0.5 text-xs">{item.group}</span>
        <span className="text-xs text-fd-muted-foreground">{item.status}</span>
        {item.fixable && <span className="text-xs font-medium text-fd-primary">Auto-fix</span>}
      </div>
      <p>{item.summary}</p>
      {item.setting && <code className="block break-all text-xs text-fd-muted-foreground">{item.setting}</code>}
      {item.alias && item.group === 'Health' && <p>In summary.txt: <code>{item.alias}</code></p>}
      {item.before !== undefined && <details>
        <summary className="cursor-pointer font-medium">{item.after ? 'Before and after' : 'Example'}</summary>
        {[item.before, item.after].map((source, i) => source !== undefined && <div key={i} className="my-3">
          {item.after && <strong>{i ? 'After' : 'Before'}</strong>}
          <pre className="my-2 overflow-auto rounded-lg bg-fd-muted p-3 text-xs"><code>{source || '(empty script)'}</code></pre>
          <a className="underline" href={playgroundUrl({ source, godot: '4.8',
            levels: item.group === 'Godot' && item.alias ? { [item.alias]: 1 } : {} })}>
            Open {item.after ? (i ? 'corrected script' : 'original script') : 'example'} in Playground
          </a>
        </div>)}
      </details>}
      <a className="inline-block text-fd-primary underline" href={base + '/reference/' + item.link}>
        {item.group} reference &rarr;
      </a>
    </article>)}
  </div>;
}
