import path from 'node:path';

export type ProductId = 'gdtest' | 'gdhealth' | 'gdtidy' | 'gdcompile';

export type ProductDocsSource = {
  id: ProductId;
  repoRoot: string;
  /** The tool's pages, in its repository's docs/. */
  contentDir: string;
  /** How a command of this tool is written in a GDSuite project. */
  suiteCommand: { tool: string; suite: string }[];
  /**
   * The section of gdsuite.toml that holds this tool's settings, when the
   * tool's own file has them at its top level (`[profile.ci]` in gdtest.toml
   * is `[test.profile.ci]` in gdsuite.toml).
   */
  settingsSection?: string;
};

/**
 * A tool page shown in the portal. The portal imports only the pages a
 * GDSuite user needs (writing tests, rules, settings); a tool's own install,
 * quickstart and overview pages stay on its site.
 */
export type ImportSpec = {
  product: ProductId;
  /** Page id in the tool's docs/content/docs. */
  page: string;
  /** Route in the portal, without leading slash. */
  to: string;
  /** Replaces the page's title, to fit the portal's navigation. */
  title?: string;
  /** Replaces the page's description. */
  description?: string;
  /** Only these `## ` sections of the page, to split one page in two. */
  sections?: string[];
  /** With `sections`: keep the text before the first section too. */
  intro?: boolean;
  /**
   * A part of a page assembled from several (see `combinedPages`): the `## `
   * heading it goes under, its own headings one level down.
   */
  heading?: string;
  /** With `heading`: drop the part's first heading, which `heading` replaces. */
  unwrap?: boolean;
};

/**
 * A page made of several parts, in this order: `before` (a file in
 * content/parts, written here), the import specs whose `to` is this page,
 * then `after`.
 */
export type CombinedPage = {
  title: string;
  description: string;
  before?: string;
  after?: string;
  /** The heading of the tool's table gdsuite's own options join; the first table otherwise. */
  into?: string;
};

export type ImportedDocPage = {
  product: ProductId;
  sourcePath: string;
  outputPath: string;
  route: string;
  title: string;
  description?: string;
};

const workspaceRoot = path.resolve(process.cwd(), '..', '..');

function source(
  id: ProductId,
  suiteCommand: ProductDocsSource['suiteCommand'],
  settingsSection?: string,
): ProductDocsSource {
  return {
    id,
    repoRoot: path.join(workspaceRoot, id),
    contentDir: path.join(workspaceRoot, id, 'docs'),
    suiteCommand,
    settingsSection,
  };
}

export const productSources: Record<ProductId, ProductDocsSource> = {
  gdtest: source(
    'gdtest',
    [
      { tool: 'gdtest migrate', suite: 'gdsuite migrate' },
      { tool: 'gdtest', suite: 'gdsuite test' },
    ],
    'test',
  ),
  gdhealth: source(
    'gdhealth',
    [
      { tool: 'gdhealth health', suite: 'gdsuite health' },
      { tool: 'gdhealth', suite: 'gdsuite health' },
    ],
    'health',
  ),
  gdtidy: source('gdtidy', [
    { tool: 'gdtidy fmt', suite: 'gdsuite fmt' },
    { tool: 'gdtidy lint', suite: 'gdsuite lint' },
  ]),
  gdcompile: source('gdcompile', [{ tool: 'gdcompile', suite: 'gdsuite compile' }]),
};

export const importSpecs: ImportSpec[] = [
  // Testing: writing and running tests
  { product: 'gdtest', page: 'guide-first-test', to: 'testing/first-test', title: 'Your first test' },
  { product: 'gdtest', page: 'scene-runner', to: 'testing/scenes', title: 'Testing scenes and input' },
  { product: 'gdtest', page: 'mocking', to: 'testing/mocks', title: 'Replacing dependencies' },
  { product: 'gdtest', page: 'snapshots', to: 'testing/snapshots', title: 'Snapshot tests' },
  { product: 'gdtest', page: 'running-tests', to: 'testing/running', title: 'Filters, tags and coverage', sections: ['Reading a failure', 'Choosing what runs', 'Tags', 'Focus and skip', 'Coverage', 'CI'], intro: true },
  { product: 'gdtest', page: 'running-tests', to: 'testing/advanced', title: 'Property tests, benchmarks and more', description: 'HTML reports, property tests, benchmarks and mutation testing.', sections: ['HTML report', 'Property tests', 'Benchmarks', 'Mutation testing'] },

  // Adding GDSuite to an existing project
  { product: 'gdtidy', page: 'migrate-from-gdtoolkit', to: 'existing-project/from-gdtoolkit', title: 'Coming from gdtoolkit' },
  { product: 'gdtest', page: 'migrate-from-gut', to: 'existing-project/from-gut', title: 'Coming from GUT' },
  { product: 'gdtest', page: 'migrate-from-gdunit4', to: 'existing-project/from-gdunit4', title: 'Coming from gdUnit4' },

  // Reference, by feature: what each reports, then its settings and options.
  { product: 'gdtidy', page: 'formatting', to: 'reference/formatting-style', title: 'Formatting style', description: 'Every change formatting makes, and how to keep a part of a script as written.' },
  { product: 'gdtidy', page: 'cli-reference', to: 'reference/fmt', heading: 'Options', unwrap: true, sections: ['`gdtidy fmt`'] },
  { product: 'gdtidy', page: 'configuration', to: 'reference/fmt', heading: 'Settings', sections: ['fmt', 'exclude'] },
  { product: 'gdtidy', page: 'rules', to: 'reference/lint-rules', title: 'Lint rules', description: 'Every lint rule, its default and options, and how to turn it on or off.' },
  { product: 'gdtidy', page: 'cli-reference', to: 'reference/lint', heading: 'Options', unwrap: true, sections: ['`gdtidy lint`'] },
  { product: 'gdtidy', page: 'configuration', to: 'reference/lint', heading: 'Settings', sections: ['lint', 'exclude'] },
  { product: 'gdcompile', page: 'what-it-reports', to: 'reference/compile-findings', title: 'Compile findings', description: 'What the compile check reports, how to change it, and what it can\'t see.' },
  { product: 'gdcompile', page: 'cli-reference', to: 'reference/compile', heading: 'Options' },
  { product: 'gdtest', page: 'cli-reference', to: 'reference/test', heading: 'Options' },
  { product: 'gdtest', page: 'configuration', to: 'reference/test', heading: 'Settings' },
  { product: 'gdtest', page: 'assertions', to: 'reference/assertions', title: 'Assertions' },
  { product: 'gdtest', page: 'ref-mock-api', to: 'reference/mock-api', title: 'Mock API' },
  { product: 'gdtest', page: 'ref-scene-runner-api', to: 'reference/scene-runner-api', title: 'Scene runner API' },
  { product: 'gdhealth', page: 'interpreting-reports', to: 'reference/health-metrics', title: 'Health metrics', description: 'What each number and finding means, and the setting that changes it.' },
  { product: 'gdhealth', page: 'cli-reference', to: 'reference/health', heading: 'Options' },
  { product: 'gdhealth', page: 'configuration', to: 'reference/health', heading: 'Settings' },
];

/** The reference page of each action: its options, then its settings. */
export const combinedPages: Record<string, CombinedPage> = {
  'reference/fmt': {
    title: 'Formatting: options & settings',
    description: 'Every option of gdsuite fmt, and the [fmt] section of gdsuite.toml.',
    before: 'fmt.mdx',
  },
  'reference/lint': {
    title: 'Linting: options & settings',
    description: 'Every option of gdsuite lint, and the [lint] section of gdsuite.toml.',
    before: 'lint.mdx',
  },
  'reference/compile': {
    title: 'Godot errors & warnings: options & settings',
    description: 'Every option of gdsuite compile, and the settings that change what it reports.',
    before: 'compile.mdx',
    after: 'compile-settings.mdx',
  },
  'reference/test': {
    title: 'Tests: options & settings',
    description: 'Every option of gdsuite test, and the [test] section of gdsuite.toml with its profiles.',
    before: 'test.mdx',
    into: 'Output',
  },
  'reference/health': {
    title: 'Code health: options & settings',
    description: 'Every option of gdsuite health, and the [health] sections of gdsuite.toml.',
    before: 'health.mdx',
  },
};
