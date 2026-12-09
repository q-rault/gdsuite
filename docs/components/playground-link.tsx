'use client';

import type { ReactNode } from 'react';
import { playgroundUrl, type GodotVersion } from '@/components/playground';

/** A link that opens the Playground on `source`. */
export function PlaygroundLink({
  source,
  godot = '4.7',
  children = 'Edit it live in the Playground',
}: {
  source: string;
  godot?: GodotVersion;
  children?: ReactNode;
}) {
  return (
    <a href={playgroundUrl({ source, godot, levels: {} })} className="text-sm">
      {children} →
    </a>
  );
}
