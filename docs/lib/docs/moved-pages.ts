/**
 * Pages that moved, from their old route to their new one (without the
 * leading slash). The old routes stay as redirects, so links from published
 * READMEs, tool docs and bookmarks keep working, and imported tool pages are
 * rewritten to the new routes.
 */
export const movedPages: Record<string, string> = {
  'try-it': 'first-steps',
  formatting: 'check/formatting',
  linting: 'check/linting',
  compiling: 'check/compiling',
  'code-health': 'check/code-health',
  'writing-tests/first-test': 'testing/first-test',
  'writing-tests/scenes': 'testing/scenes',
  'writing-tests/mocks': 'testing/mocks',
  'writing-tests/snapshots': 'testing/snapshots',
  'writing-tests/running': 'testing/running',
  'writing-tests/advanced': 'testing/advanced',
};

/** `/old#a` → `/new#a`; other links unchanged. */
export function movedLink(link: string): string {
  const match = /^\/([^#?]*)(.*)$/.exec(link);
  if (!match) return link;
  const target = movedPages[match[1].replace(/\/$/, '')];
  return target ? `/${target}${match[2]}` : link;
}
