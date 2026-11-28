import fs from 'node:fs';
import path from 'node:path';
import {
  AUTHORED_CONTENT_DIR,
  GENERATED_CONTENT_DIR,
  IMPORTED_PUBLIC_DIR,
} from './imported-docs';
import {
  importSpecs,
  productSources,
  type ImportSpec,
  type ImportedDocPage,
  type ProductDocsSource,
  type ProductId,
} from './product-sources';

const FRONTMATTER_RE = /^---\r?\n([\s\S]*?)\r?\n---\r?\n?/;
const CODE_FENCE_WITH_FILE_RE =
  /```(\w+)([^\n`]*?)\sfile="([^"]+)"(?:\sregion="([^"]+)")?([^\n`]*)\n([\s\S]*?)```/g;
// `/docs/page`, `/docs/page#a`, and the tool's home: `/docs`, `/docs#a`.
const ABSOLUTE_DOC_LINK_RE = /\]\(\/docs(?:\/([^)#]*))?(#[^)]+)?\)/g;
const RELATIVE_DOC_LINK_RE = /\]\(((?:\.\.\/|\.\/)?[^)#]+?)(#[^)]+)?\)/g;
const ABSOLUTE_IMAGE_RE = /(!\[[^\]]*\]\()(\/[^)\s]+)\)/g;
const RELATIVE_IMPORT_RE =
  /^\s*import\s.+?from\s+['"](\.\/|\.\.\/)/m;

function main() {
  prepareGeneratedTree();

  const available = new Set<ProductId>();
  for (const source of Object.values(productSources)) {
    // A tool release from before its docs site has no pages to import.
    if (!fs.existsSync(source.contentDir)) {
      console.warn(`${source.id} has no docs at ${source.contentDir}; its pages are left out`);
      continue;
    }
    available.add(source.id);
    if (fs.existsSync(source.publicDir)) {
      copyDir(source.publicDir, path.join(IMPORTED_PUBLIC_DIR, source.id));
    }
  }

  const imported: ImportedDocPage[] = [];
  for (const spec of importSpecs) {
    if (!available.has(spec.product)) continue;
    imported.push(importPage(spec));
  }

  console.log(`synced docs content: ${imported.length} imported tool pages`);
}

function prepareGeneratedTree() {
  fs.rmSync(GENERATED_CONTENT_DIR, { recursive: true, force: true });
  fs.rmSync(IMPORTED_PUBLIC_DIR, { recursive: true, force: true });
  copyDir(AUTHORED_CONTENT_DIR, GENERATED_CONTENT_DIR);
}

function importPage(spec: ImportSpec): ImportedDocPage {
  const source = productSources[spec.product];
  const sourcePath = path.join(source.contentDir, `${spec.page}.mdx`);
  assertPathExists(sourcePath, `${source.id} has no page ${spec.page}.mdx at ${sourcePath}`);

  // Checked out on Windows, the tools' pages may have CRLF line endings.
  const original = fs.readFileSync(sourcePath, 'utf8').replace(/\r\n/g, '\n');
  if (RELATIVE_IMPORT_RE.test(original)) {
    throw new Error(
      `${source.id} page ${sourcePath} uses a relative import; imported pages must be self-contained MDX.`,
    );
  }

  let rewritten = rewriteImportedPage(source, original, routeFor(source));
  rewritten = rewriteCommands(source, rewritten);
  rewritten = rewriteSettings(source, rewritten);
  if (spec.title) rewritten = replaceTitle(rewritten, spec.title);

  const outputPath = path.join(GENERATED_CONTENT_DIR, `${spec.to}.mdx`);
  if (fs.existsSync(outputPath)) {
    throw new Error(`${spec.to} is both an authored page and imported from ${source.id}`);
  }
  fs.mkdirSync(path.dirname(outputPath), { recursive: true });
  fs.writeFileSync(outputPath, rewritten);

  const { title, description } = parseFrontmatter(rewritten);
  return { product: source.id, sourcePath, outputPath, route: `/${spec.to}`, title, description };
}

/** Where a page of a tool lives: in the portal when imported, else on the tool's site. */
function routeFor(source: ProductDocsSource): (pageId: string) => string {
  const imported = new Map(
    importSpecs
      .filter((spec) => spec.product === source.id)
      .map((spec) => [spec.page, `/${spec.to}`] as const),
  );
  return (pageId) => {
    if (pageId === '' || pageId === 'index') return source.siteUrl;
    return imported.get(pageId) ?? `${source.siteUrl}/${pageId}`;
  };
}

function replaceTitle(contents: string, title: string): string {
  return contents.replace(FRONTMATTER_RE, (block) =>
    block.replace(/^title:.*$/m, `title: ${JSON.stringify(title)}`),
  );
}

const FENCE_RE = /```(\w*)([^\n]*)\n([\s\S]*?)```/g;
const INLINE_CODE_RE = /`([^`\n]+)`/g;

/**
 * Shows the tool's commands as a GDSuite user runs them, in code blocks and
 * inline code: `gdtest --filter x` becomes `gdsuite test -- --filter x`.
 */
function rewriteCommands(source: ProductDocsSource, contents: string): string {
  const rewriteLine = (line: string) => {
    for (const { tool, suite } of source.suiteCommand) {
      const pattern = `^(\\s*(?:\\$\\s+)?)${tool.replace(/ /g, '\\s+')}(?=\\s|$)(.*)$`;
      const match = new RegExp(pattern).exec(line);
      if (!match) continue;
      const rest = match[2].trim();
      return `${match[1]}${rest === '' ? suite.replace(/\s*--$/, '') : `${suite} ${rest}`}`;
    }
    return line;
  };
  return mapOutsideFences(
    contents,
    (fence, lang) =>
      ['sh', 'bash', 'shell', 'console', ''].includes(lang)
        ? fence.split('\n').map(rewriteLine).join('\n')
        : fence,
    (text) => text.replace(INLINE_CODE_RE, (_match, code) => `\`${rewriteLine(code)}\``),
  );
}

/**
 * Shows the tool's settings as they are written in gdsuite.toml: in TOML
 * blocks, `[groups]` becomes `[health.groups]`, and keys before any section
 * go under `[test]`.
 */
function rewriteSettings(source: ProductDocsSource, contents: string): string {
  const section = source.settingsSection;
  if (!section) return contents;
  const toolFile = `${source.id}.toml`;
  return mapOutsideFences(
    contents,
    (fence, lang) => {
      if (lang !== 'toml') return fence;
      const lines = fence.split('\n');
      const firstKey = lines.findIndex((line) => /^\s*[A-Za-z0-9_"-]+\s*=/.test(line));
      const firstHeader = lines.findIndex((line) => /^\s*\[/.test(line));
      const out = lines.map((line) =>
        line
          .replace(/^(\s*\[\[?)([A-Za-z0-9_.-]+)(\]\]?)/, (match, open, name, close) =>
            name === section || name.startsWith(`${section}.`) ? match : `${open}${section}.${name}${close}`,
          )
          .replaceAll(toolFile, 'gdsuite.toml'),
      );
      if (firstKey !== -1 && (firstHeader === -1 || firstKey < firstHeader)) {
        let at = 0;
        while (at < firstKey && /^\s*(#.*)?$/.test(out[at])) at += 1;
        out.splice(at, 0, `[${section}]`);
      }
      return out.join('\n');
    },
    (text) => text,
  );
}

/** Applies `inFence` to the body of each code block and `outside` to the rest. */
function mapOutsideFences(
  contents: string,
  inFence: (body: string, lang: string) => string,
  outside: (text: string) => string,
): string {
  let result = '';
  let last = 0;
  for (const match of contents.matchAll(FENCE_RE)) {
    const [whole, lang, meta, body] = match;
    result += outside(contents.slice(last, match.index));
    result += `\`\`\`${lang}${meta}\n${inFence(body, lang)}\`\`\``;
    last = match.index! + whole.length;
  }
  return result + outside(contents.slice(last));
}

function rewriteImportedPage(
  source: ProductDocsSource,
  contents: string,
  route: (pageId: string) => string,
): string {
  const withInlineSnippets = contents.replace(
    CODE_FENCE_WITH_FILE_RE,
    (_match, lang, beforeFile, fileAttr, region, afterRegion) => {
      const resolved = resolveSnippetPath(source, fileAttr);
      const snippetSource = fs.readFileSync(resolved, 'utf8');
      const snippet = region ? extractRegion(snippetSource, region, resolved) : snippetSource.trimEnd();
      const meta = `${beforeFile}${afterRegion}`.trim();
      const metaSuffix = meta.length > 0 ? ` ${meta}` : '';
      return `\`\`\`${lang}${metaSuffix}\n${snippet}\n\`\`\``;
    },
  );

  const rewrittenAbsolute = withInlineSnippets.replace(
    ABSOLUTE_DOC_LINK_RE,
    (_match, target = '', hash = '') => {
      const pageId = target.replace(/\/+$/, '').split('/').pop() ?? '';
      return `](${route(pageId)}${hash})`;
    },
  );

  // An image at /x.png in the tool's site lives at /products/<id>/x.png here.
  const rewrittenImages = rewrittenAbsolute.replace(
    ABSOLUTE_IMAGE_RE,
    (match, prefix, target) => {
      if (!fs.existsSync(path.join(source.publicDir, target))) return match;
      return `${prefix}/products/${source.id}${target})`;
    },
  );

  return rewrittenImages.replace(RELATIVE_DOC_LINK_RE, (match, target, hash = '') => {
    if (
      target.startsWith('http://') ||
      target.startsWith('https://') ||
      target.startsWith('mailto:') ||
      target.startsWith('#') ||
      target.startsWith('/')
    ) {
      return match;
    }

    const normalized = target.replace(/^\.\//, '').replace(/\/index$/, '').replace(/\.mdx?$/, '');
    const pageId = path.basename(normalized);
    if (!fs.existsSync(path.join(source.contentDir, `${pageId}.mdx`))) return match;
    return `](${route(pageId)}${hash})`;
  });
}

function resolveSnippetPath(source: ProductDocsSource, rawPath: string): string {
  const candidates = [
    path.resolve(source.repoRoot, rawPath),
    path.resolve(source.contentDir, '..', '..', rawPath),
  ];

  for (const candidate of candidates) {
    if (fs.existsSync(candidate)) return candidate;
  }

  throw new Error(`unable to resolve snippet file "${rawPath}" for ${source.id}`);
}

function extractRegion(source: string, region: string, filePath: string): string {
  const lines = source.split('\n');
  const start = lines.findIndex((line) => line.trim() === `# region: ${region}`);
  if (start === -1) throw new Error(`region "${region}" not found in ${filePath}`);
  const end = lines.findIndex((line, index) => index > start && line.trim() === '# endregion');
  if (end === -1) throw new Error(`missing # endregion after region "${region}" in ${filePath}`);
  return lines.slice(start + 1, end).join('\n').trimEnd();
}

function parseFrontmatter(contents: string): { title: string; description?: string } {
  const match = contents.match(FRONTMATTER_RE);
  if (!match) {
    return { title: 'Untitled' };
  }

  const lines = match[1].split(/\r?\n/);
  const values: Record<string, string> = {};
  for (const line of lines) {
    const separator = line.indexOf(':');
    if (separator === -1) continue;
    const key = line.slice(0, separator).trim();
    const value = line.slice(separator + 1).trim().replace(/^['"]|['"]$/g, '');
    values[key] = value;
  }

  return {
    title: values.title ?? 'Untitled',
    description: values.description,
  };
}

function copyDir(sourceDir: string, targetDir: string) {
  fs.mkdirSync(targetDir, { recursive: true });
  for (const entry of fs.readdirSync(sourceDir, { withFileTypes: true })) {
    const sourcePath = path.join(sourceDir, entry.name);
    const targetPath = path.join(targetDir, entry.name);
    if (entry.isDirectory()) {
      copyDir(sourcePath, targetPath);
    } else {
      fs.copyFileSync(sourcePath, targetPath);
    }
  }
}

function assertPathExists(targetPath: string, message: string) {
  if (!fs.existsSync(targetPath)) {
    throw new Error(message);
  }
}

main();
