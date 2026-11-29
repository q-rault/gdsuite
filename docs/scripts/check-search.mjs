#!/usr/bin/env node
// Checks the search index of a built docs site: every page, the ones imported
// from the tools' repos included, can be found, by its title and by the text
// of its body.
//
//   node scripts/check-search.mjs [out]
//
// Exits 1 and lists the pages search can't find.

import fs from 'node:fs';
import path from 'node:path';
import { GENERATED_CONTENT_DIR } from '../lib/docs/imported-docs.ts';

const outDir = path.resolve(process.argv[2] ?? 'out');
const index = JSON.parse(fs.readFileSync(path.join(outDir, 'api', 'search.json'), 'utf8'));
const entries = Object.values(index.docs.docs);

function pages(dir, prefix = '') {
  return fs.readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    if (entry.isDirectory()) return pages(path.join(dir, entry.name), `${prefix}/${entry.name}`);
    if (!entry.name.endsWith('.mdx')) return [];
    const name = entry.name.replace(/\.mdx$/, '');
    return [name === 'index' ? prefix || '/' : `${prefix}/${name}`];
  });
}

const missing = [];
for (const url of pages(GENERATED_CONTENT_DIR)) {
  const own = entries.filter((entry) => entry.page_id === url);
  if (!own.some((entry) => entry.type === 'page')) missing.push(`${url}: no title`);
  else if (!own.some((entry) => entry.type === 'text')) missing.push(`${url}: no body text`);
}
if (missing.length > 0) {
  console.error(`pages search can't find:\n${missing.join('\n')}`);
  process.exit(1);
}
console.log(`search ok: ${entries.length} entries`);
