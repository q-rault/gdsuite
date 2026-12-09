'use client';

import { useState } from 'react';
import { Playground, playgroundUrl, type GodotVersion, type Levels } from '@/components/playground';

/** An example's code with a "Try it" that opens a small playground on it. */
export function TryIt({
  source,
  godot = '4.7',
  levels = {},
}: {
  source: string;
  godot?: GodotVersion;
  levels?: Levels;
}) {
  const [open, setOpen] = useState(false);
  return (
    <div className="not-prose my-3">
      {open ? (
        <Playground initial={{ source, godot, levels }} shareable={false} compact />
      ) : (
        <>
          <pre className="overflow-auto rounded-lg border bg-fd-card p-3 text-sm [tab-size:4]">{source}</pre>
          <div className="mt-1 flex gap-3 text-sm">
            <button type="button" onClick={() => setOpen(true)} className="underline">
              Try it
            </button>
            <a href={playgroundUrl({ source, godot, levels })} className="underline">
              Open in Playground
            </a>
          </div>
        </>
      )}
    </div>
  );
}
