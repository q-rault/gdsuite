import { spawnSync } from 'node:child_process';

const root = process.env.DOCS_SITE_ROOT ?? '/gdsuite-workbench';
const env = { ...process.env, DOCS_PRODUCT: 'workbench', DOCS_SITE_ROOT: root, DOCS_VERSION_PATH: '' };
const [mode, ...args] = process.argv.slice(2);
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
  throw new Error('Use npm run dev:workbench or npm run build:workbench.');
}
