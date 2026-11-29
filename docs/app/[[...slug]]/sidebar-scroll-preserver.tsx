'use client';

import { useEffect } from 'react';
import { usePathname } from 'next/navigation';

// The sidebar is mounted again on each navigation, which resets its scroll.
// Its position is kept here, one for the whole sidebar, so a click on a link
// leaves the menu where it was. sessionStorage keeps it across full page loads
// too, such as a change of version.
const STORAGE_KEY = 'gdsuite-docs:sidebar-scroll';
let savedScroll: number | undefined;

function readSaved(): number {
  if (savedScroll !== undefined) return savedScroll;
  try {
    return Number(sessionStorage.getItem(STORAGE_KEY)) || 0;
  } catch {
    return 0;
  }
}

function save(value: number) {
  savedScroll = value;
  try {
    sessionStorage.setItem(STORAGE_KEY, String(value));
  } catch {
    // Storage can be blocked; the in-memory value still works.
  }
}

function sidebarViewport(): HTMLElement | null {
  const viewports = document.querySelectorAll<HTMLElement>(
    '[data-radix-scroll-area-viewport]',
  );
  for (const viewport of viewports) {
    if (viewport.offsetParent !== null) return viewport;
  }
  return viewports[0] ?? null;
}

/** Brings the current page's link into view when it is outside the sidebar's visible part. */
function revealActiveLink(viewport: HTMLElement) {
  const active = viewport.querySelector<HTMLElement>('a[data-active="true"]');
  if (!active) return;
  const box = viewport.getBoundingClientRect();
  const link = active.getBoundingClientRect();
  if (link.top < box.top || link.bottom > box.bottom) {
    active.scrollIntoView({ block: 'center' });
  }
}

export function SidebarScrollPreserver() {
  const pathname = usePathname();

  useEffect(() => {
    let viewport: HTMLElement | null = null;
    const handleScroll = () => {
      if (viewport) save(viewport.scrollTop);
    };

    // Wait a frame, so the sidebar of the new page is in the DOM.
    const frame = requestAnimationFrame(() => {
      viewport = sidebarViewport();
      if (!viewport) return;
      viewport.scrollTop = readSaved();
      revealActiveLink(viewport);
      save(viewport.scrollTop);
      viewport.addEventListener('scroll', handleScroll, { passive: true });
    });

    return () => {
      cancelAnimationFrame(frame);
      viewport?.removeEventListener('scroll', handleScroll);
    };
  }, [pathname]);

  return null;
}
