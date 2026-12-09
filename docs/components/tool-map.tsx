import Link from 'next/link';
import type { ReactNode } from 'react';

/**
 * How GDSuite's tools fit together, top to bottom: where you use GDSuite,
 * the gdsuite program, the tools behind each feature, and the two libraries
 * that read GDScript as Godot does. Each tool lists what it relies on.
 */

type Base = 'gdanalyzer' | 'gdsyntax' | 'Godot';

const BASE_STYLE: Record<Base, string> = {
  gdanalyzer: 'border-sky-500/40 bg-sky-500/10 text-sky-800 dark:text-sky-300',
  gdsyntax: 'border-violet-500/40 bg-violet-500/10 text-violet-800 dark:text-violet-300',
  Godot: 'border-emerald-500/40 bg-emerald-500/10 text-emerald-800 dark:text-emerald-300',
};

function Chip({ name }: { name: Base }) {
  return (
    <span className={`rounded-full border px-2 py-0.5 text-xs font-medium ${BASE_STYLE[name]}`}>
      {name}
    </span>
  );
}

function Layer({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-2">
      <div className="text-xs font-semibold uppercase tracking-wide text-fd-muted-foreground">
        {label}
      </div>
      {children}
    </div>
  );
}

function Box({
  title,
  href,
  children,
  uses,
  className = '',
}: {
  title: ReactNode;
  href?: string;
  children: ReactNode;
  uses?: Base[];
  className?: string;
}) {
  return (
    <div className={`flex flex-col gap-1.5 rounded-lg border bg-fd-card p-3 text-sm ${className}`}>
      <div className="font-semibold text-fd-foreground">
        {href ? (
          <Link href={href} className="no-underline hover:underline">
            {title}
          </Link>
        ) : (
          title
        )}
      </div>
      <div className="text-fd-muted-foreground">{children}</div>
      {uses && (
        <div className="mt-auto flex flex-wrap items-center gap-1 pt-1">
          <span className="text-xs text-fd-muted-foreground">relies on</span>
          {uses.map((name) => (
            <Chip key={name} name={name} />
          ))}
        </div>
      )}
    </div>
  );
}

function Down() {
  return (
    <div aria-hidden className="text-center text-fd-muted-foreground">
      ↓
    </div>
  );
}

export function ToolMap() {
  return (
    <figure className="not-prose my-6 flex flex-col gap-2">
      <Layer label="Where you use it">
        <div className="grid grid-cols-2 gap-2 md:grid-cols-4">
          <Box title="The Godot addon" href="/editor">Check button, Problems and Tests docks</Box>
          <Box title="A terminal, CI" href="/reference/commands">
            <code>gdsuite check</code>, <code>gdsuite test</code>
          </Box>
          <Box title="Code editors" href="/editor/other-editors">
            VS Code, Zed, Neovim… through <code>gdsuite lsp</code>
          </Box>
          <Box title="The Playground" href="/playground">In your browser, as WebAssembly</Box>
        </div>
      </Layer>
      <Down />
      <Layer label="One program">
        <Box title="gdsuite" uses={['gdanalyzer', 'gdsyntax']}>
          One command and one settings file (<code>gdsuite.toml</code>) for every tool built into it.
          Its own features: the language server, <code>typing</code>, <code>unused</code>,{' '}
          <code>signals</code>.
        </Box>
      </Layer>
      <Down />
      <Layer label="The tools built into it">
        <div className="grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-4">
          <Box title="gdtidy" href="/check/formatting" uses={['gdsyntax']}>
            Formatting and linting
          </Box>
          <Box title="gdcompile" href="/check/compiling" uses={['gdanalyzer', 'gdsyntax', 'Godot']}>
            Godot errors &amp; warnings: gdanalyzer as you type (<code>--fast</code>), Godot itself
            for the full check
          </Box>
          <Box title="gdtest" href="/testing" uses={['gdsyntax', 'Godot']}>
            Runs your tests inside Godot, without a window
          </Box>
          <Box title="gdhealth" href="/check/code-health" uses={['gdanalyzer', 'gdsyntax']}>
            Code health: size, complexity, the dependency graph
          </Box>
        </div>
      </Layer>
      <Down />
      <Layer label="What they rely on">
        <div className="grid grid-cols-1 gap-2 md:grid-cols-3">
          <Box title={<Chip name="gdanalyzer" />} href="/how-close" className="border-sky-500/40">
            Godot&apos;s GDScript analyzer, ported: types, errors and warnings with Godot&apos;s
            messages, for each Godot version&apos;s engine API. Relies on gdsyntax.
          </Box>
          <Box title={<Chip name="gdsyntax" />} className="border-violet-500/40">
            Godot&apos;s parsers, ported: scripts, scenes and resources (<code>.tscn</code>,{' '}
            <code>.tres</code>) and shaders, read exactly as Godot reads them.
          </Box>
          <Box title={<Chip name="Godot" />} href="/godot-versions" className="border-emerald-500/40">
            The engine you already have, started without a window: it has the last word on
            errors, and runs your tests.
          </Box>
        </div>
      </Layer>
      <figcaption className="mt-2 text-center text-xs text-fd-muted-foreground">
        Top to bottom: where you use GDSuite, the program, its tools, and what they rely on.
      </figcaption>
    </figure>
  );
}
