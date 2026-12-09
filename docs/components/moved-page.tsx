'use client';

import Link from 'next/link';
import { useEffect } from 'react';

/**
 * The old address of a page that moved: sends the reader to the new one,
 * keeping the #anchor. Without JavaScript, the meta refresh and the link do.
 */
export function MovedPage({ to }: { to: string }) {
  const href = `${process.env.NEXT_PUBLIC_BASE_PATH ?? ''}/${to}`;
  useEffect(() => {
    window.location.replace(href + window.location.hash);
  }, [href]);
  return (
    <main className="mx-auto max-w-xl p-8">
      <meta httpEquiv="refresh" content={`0; url=${href}`} />
      <meta name="robots" content="noindex" />
      <p>
        This page moved: <Link href={`/${to}`}>go to its new address</Link>.
      </p>
    </main>
  );
}
