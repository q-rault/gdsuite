// `npm run dev`: the docs server, and a new sync of the pages whenever one
// changes in content/docs or in ../crates/<tool>/docs.
import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

const docsRoot = path.resolve(import.meta.dirname, '..');
const workspace = path.resolve(docsRoot, '..', 'crates');
const tools = ['gdtidy', 'gdcompile', 'gdtest', 'gdhealth'];
const npm = process.platform === 'win32' ? 'npm.cmd' : 'npm';

function sync() {
  const result = spawnSync(npm, ['run', '-s', 'sync-content'], {
    cwd: docsRoot,
    stdio: 'inherit',
    shell: process.platform === 'win32',
  });
  return result.status === 0;
}

if (!sync()) process.exit(1);

const product = process.env.DOCS_PRODUCT;
const watched = (product === 'workbench' || product === 'engine'
  ? [path.join(docsRoot, 'content', product)]
  : [
      path.join(docsRoot, 'content', 'docs'),
      path.join(docsRoot, 'content', 'parts'),
      ...tools.map((tool) => path.join(workspace, tool, 'docs')),
    ]).filter((dir) => fs.existsSync(dir));

let timer;
for (const dir of watched) {
  fs.watch(dir, { recursive: true }, (_event, file) => {
    if (!file || !/\.(mdx?|json|gd|toml|cfg)$/.test(file)) return;
    clearTimeout(timer);
    timer = setTimeout(() => {
      console.log(`docs: ${path.relative(workspace, path.join(dir, file))} changed, syncing`);
      sync();
    }, 200);
  });
}
console.log(`docs: watching ${watched.map((dir) => path.relative(workspace, dir)).join(', ')}`);

const next = spawn(npm, ['exec', '--', 'next', 'dev', '--turbopack', ...process.argv.slice(2)], {
  cwd: docsRoot,
  stdio: 'inherit',
  shell: process.platform === 'win32',
});
next.on('exit', (code) => process.exit(code ?? 0));
for (const signal of ['SIGINT', 'SIGTERM']) process.on(signal, () => next.kill(signal));
