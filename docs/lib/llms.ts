import fs from 'node:fs';
import path from 'node:path';
import { source } from '@/lib/source';
import { isWorkbench } from '@/lib/docs/site';
import { GENERATED_CONTENT_DIR } from '@/lib/docs/imported-docs';

const SITE = `https://q-rault.github.io${process.env.NEXT_PUBLIC_BASE_PATH ?? ''}`;
const FRONTMATTER_RE = /^---\r?\n[\s\S]*?\r?\n---\r?\n/;

type TreeNode = { url?: string; index?: { url: string }; children?: TreeNode[] };

/** The pages in the sidebar's order. */
function pages() {
  const order = new Map<string, number>();
  const walk = (nodes: TreeNode[]) => {
    for (const node of nodes) {
      if (node.index) order.set(node.index.url, order.size);
      if (node.url) order.set(node.url, order.size);
      if (node.children) walk(node.children);
    }
  };
  walk(source.pageTree.children as TreeNode[]);
  return [...source.getPages()].sort(
    (a, b) => (order.get(a.url) ?? Infinity) - (order.get(b.url) ?? Infinity),
  );
}

/** llms.txt: what the site is, and a link to each page with its summary. */
export function llmsIndex(): string {
  const lines = [
    isWorkbench ? '# GDSuite Workbench' : '# GDSuite',
    '',
    isWorkbench
      ? '> An experimental desktop editor for scenes and scripts in Godot 4.8 projects.'
      : '> Format, lint, compile-check, test and measure the health of a Godot project, with one command (`gdsuite check`) and one settings file (`gdsuite.toml`).',
    '',
    `The whole site as one text file: ${SITE}/llms-full.txt`,
    '',
    '## Pages',
    '',
    ...pages().map(
      (page) =>
        `- [${page.data.title}](${SITE}${page.url})${page.data.description ? `: ${page.data.description}` : ''}`,
    ),
  ];
  return `${lines.join('\n')}\n`;
}

/** A page's MDX, without its front matter. */
function markdown(file: string): string {
  const text = fs.readFileSync(path.join(GENERATED_CONTENT_DIR, file), 'utf8');
  return text.replace(FRONTMATTER_RE, '').trim();
}

/** llms-full.txt: every page's MDX, in the sidebar's order. */
export function llmsFull(): string {
  const texts = pages().map(
    (page) => `# ${page.data.title}\n\nURL: ${SITE}${page.url}\n\n${markdown(page.path)}`,
  );
  return `${texts.join('\n\n---\n\n')}\n`;
}
