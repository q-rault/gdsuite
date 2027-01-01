import { spawnSync } from 'node:child_process';

const [product, mode, ...args] = process.argv.slice(2);
const roots = { workbench: '/gdsuite-workbench', engine: '/gdsuite/engine' };
if (product !== 'workbench' && product !== 'engine') throw new Error('Choose workbench or engine.');
const root = process.env.DOCS_SITE_ROOT ?? roots[product];
const env = { ...process.env, DOCS_PRODUCT: product, DOCS_SITE_ROOT: root, DOCS_VERSION_PATH: '' };
const npm = process.env.npm_execpath;

function run(...command) {
  const result = spawnSync(process.execPath, command, { env, stdio: 'inherit' });
  if (result.error) throw result.error;
  if (result.status !== 0) process.exit(result.status ?? 1);
}

if (mode === 'dev') {
  run('scripts/dev.mjs', ...args);
} else if (mode === 'build') {
  run(npm, 'run', 'sync-content');
  run(npm, 'exec', '--', 'next', 'build', ...args);
  run('scripts/check-links.mjs');
  run('--import', 'tsx', 'scripts/check-search.mjs');
} else {
  throw new Error(`Use npm run dev:${product} or npm run build:${product}.`);
}
