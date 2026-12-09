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
  // One reference page per action, its options and settings together.
  'reference/format-options': 'reference/fmt#options-of-gdtidy-fmt',
  'reference/format-settings': 'reference/fmt#settings',
  'reference/lint-options': 'reference/lint#options-of-gdtidy-lint',
  'reference/lint-settings': 'reference/lint#settings',
  'reference/compile-options': 'reference/compile#options-of-gdcompile',
  'reference/test-options': 'reference/test#options-of-gdtest',
  'reference/test-settings': 'reference/test#settings',
  'reference/health-options': 'reference/health#options-of-gdhealth',
  'reference/health-settings': 'reference/health#settings',
};

/**
 * `/old#a` → `/new#a`, and `/old` → `/new#where` when the old page is now a
 * section of the new one; other links unchanged.
 */
export function movedLink(link: string): string {
  const match = /^\/([^#?]*)(.*)$/.exec(link);
  if (!match) return link;
  const target = movedPages[match[1].replace(/\/$/, '')];
  if (!target) return link;
  const rest = match[2];
  return rest.includes('#') ? `/${target.split('#')[0]}${rest}` : `/${target}${rest}`;
}
