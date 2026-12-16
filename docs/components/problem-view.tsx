'use client';

import { useState } from 'react';
import { GODOT_COLORS as C, highlight } from '@/components/gdscript-highlight';
import { Playground, playgroundUrl, type Levels, type PanelTab } from '@/components/playground';

/** A problem, as docs/playground/src/examples.rs writes it: every field is checked by the tools. */
export type Example = {
  before: string;
  after: string;
  settings: string;
  /** What the tool says of `before`. */
  line: number;
  message: string;
  /** `gdsuite lint --fix` turns `before` into `after`. */
  fixable: boolean;
};

function Script({ label, source, line, message, color }: {
  label: string;
  source: string;
  line?: number;
  message?: string;
  color?: string;
}) {
  const lines = source.replace(/\n$/, '').split('\n');
  return (
    <figure
      className="m-0 flex min-w-0 flex-col overflow-hidden rounded-lg border text-[13px]"
      style={{ background: C.background, color: C.text, borderColor: C.border }}
    >
      <figcaption className="px-3 py-1 text-xs" style={{ background: C.panel }}>
        {label}
      </figcaption>
      <pre className="m-0 grow overflow-x-auto py-2 leading-5 [tab-size:4]">
        <code className="block w-max min-w-full">
          {lines.map((text, index) => (
            <span
              key={index}
              className="block px-3"
              style={index + 1 === line ? { background: C.errorLine } : undefined}
            >
              {text === '' ? ' ' : highlight(text)}
            </span>
          ))}
        </code>
      </pre>
      {message && (
        <p className="m-0 border-t px-3 py-1.5 text-xs" style={{ borderColor: C.border, color }}>
          Line {line}: {message}
        </p>
      )}
    </figure>
  );
}

/**
 * A problem next to its solution, with what the tool says of it, and a small
 * playground to try it in.
 */
export function ProblemView({ example, levels = {}, tab }: { example: Example; levels?: Levels; tab: PanelTab }) {
  const [open, setOpen] = useState(false);
  const { before, after, settings, line, message, fixable } = example;
  const state = { source: before, godot: '4.8' as const, levels, settings };
  return (
    <div className="not-prose my-3">
      {open ? (
        <Playground
          initial={state}
          shareable={false}
          compact
          firstTab={tab}
          answer={fixable ? undefined : after}
        />
      ) : (
        <div className="grid gap-3 md:grid-cols-2">
          <Script
            label="Problem"
            source={before}
            line={line}
            message={message}
            color={tab === 'errors' ? C.error : C.warning}
          />
          <Script label={fixable ? 'After gdsuite lint --fix' : 'A way to solve it'} source={after} />
        </div>
      )}
      {settings && (
        <details className="mt-2 text-xs text-fd-muted-foreground">
          <summary className="cursor-pointer">Settings of this example</summary>
          <pre className="my-1 overflow-x-auto rounded bg-fd-muted p-2">{settings.trim()}</pre>
        </details>
      )}
      <div className="mt-1 flex gap-3 text-sm">
        <button type="button" onClick={() => setOpen(!open)} className="cursor-pointer underline">
          {open ? 'Close' : fixable ? 'Try it and apply the fix' : 'Try it'}
        </button>
        {!open && (
          <a href={playgroundUrl(state)} className="underline">
            Open in Playground
          </a>
        )}
      </div>
    </div>
  );
}
