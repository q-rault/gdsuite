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
    // An anchor of the old page wins over where the page now starts.
    const hash = window.location.hash;
    window.location.replace(hash ? href.split('#')[0] + hash : href);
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
