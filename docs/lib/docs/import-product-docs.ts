import fs from 'node:fs';
import path from 'node:path';
import {
  AUTHORED_CONTENT_DIR,
  GENERATED_ROOT,
  PARTS_DIR,
  GENERATED_CONTENT_DIR,
} from './imported-docs';
import {
  combinedPages,
  importSpecs,
  productSources,
  type CombinedPage,
  type ImportSpec,
  type ImportedDocPage,
  type ProductDocsSource,
  type ProductId,
} from './product-sources';
import { movedLink } from './moved-pages';
import { isToolchain, product } from './site';

const FRONTMATTER_RE = /^---\r?\n([\s\S]*?)\r?\n---\r?\n?/;
const CODE_FENCE_WITH_FILE_RE =
  /```(\w+)([^\n`]*?)\sfile="([^"]+)"(?:\sregion="([^"]+)")?([^\n`]*)\n([\s\S]*?)```/g;
// `/docs/page`, `/docs/page#a`, and the tool's home: `/docs`, `/docs#a`.
const ABSOLUTE_DOC_LINK_RE = /\]\(\/docs(?:\/([^)#]*))?(#[^)]+)?\)/g;
// A link to a page of the portal itself, such as `/configure#a`.
const PORTAL_LINK_RE = /\]\((\/(?!docs(?:[/#)]|$))[^)\s]*)\)/g;
const RELATIVE_DOC_LINK_RE = /\]\(((?:\.\.\/|\.\/)?[^)#]+?)(#[^)]+)?\)/g;
const RELATIVE_IMPORT_RE =
  /^\s*import\s.+?from\s+['"](\.\/|\.\.\/)/m;

function main() {
  if (!isToolchain) {
    const source = path.join(path.dirname(AUTHORED_CONTENT_DIR), product);
    fs.rmSync(GENERATED_CONTENT_DIR, { recursive: true, force: true });
    copyDir(source, GENERATED_CONTENT_DIR);
    writeEditSources([]);
    console.log(`synced ${product} docs`);
    return;
  }

  prepareGeneratedTree();

  const imported: ImportedDocPage[] = [];
  for (const spec of importSpecs) {
    if (spec.heading) continue;
    imported.push(importPage(spec));
  }
  for (const [to, page] of Object.entries(combinedPages)) {
    const parts = importSpecs.filter((spec) => spec.to === to);
    imported.push(importCombined(to, page, parts));
  }

  if (unresolved.length > 0) {
    throw new Error(`links to pages that are not imported:\n${[...new Set(unresolved)].join('\n')}`);
  }
  writeEditSources(imported);
  console.log(`synced docs content: ${imported.length} imported tool pages`);
}

/**
 * Where each imported page comes from, for its "Edit this page" link:
 * the route without its slash, to the repository and the file in it.
 */
function writeEditSources(imported: ImportedDocPage[]) {
  const repoRoot = path.resolve(process.cwd(), '..');
  const sources: Record<string, { repo: string; path: string }> = {};
  for (const page of imported) {
    sources[page.route.slice(1)] = {
      repo: 'gdsuite',
      path: path.relative(repoRoot, page.sourcePath).split(path.sep).join('/'),
    };
  }
  fs.writeFileSync(path.join(GENERATED_ROOT, 'edit-sources.json'), `${JSON.stringify(sources, null, 2)}\n`);
}

function prepareGeneratedTree() {
  fs.rmSync(GENERATED_CONTENT_DIR, { recursive: true, force: true });
  copyDir(AUTHORED_CONTENT_DIR, GENERATED_CONTENT_DIR);
}

function importPage(spec: ImportSpec): ImportedDocPage {
  const { sourcePath, text } = renderSpec(spec);
  if (spec.title) return writePage(spec.to, replaceTitle(text, spec.title), spec.product, sourcePath);
  return writePage(spec.to, text, spec.product, sourcePath);
}

/** A page made of a file of content/parts and parts of the tools' pages. */
function importCombined(to: string, page: CombinedPage, parts: ImportSpec[]): ImportedDocPage {
  const authored = (file?: string) =>
    file ? fs.readFileSync(path.join(PARTS_DIR, file), 'utf8').replace(/\r\n/g, '\n').trim() + '\n\n' : '';
  // The part written here may list gdsuite's own options under
  // `## gdsuite options`: they join the tool's table instead of a table of
  // their own, as a reader doesn't care which program reads an option.
  let before = authored(page.before);
  let own: OptionRow[] = [];
  const ownSection = /^## gdsuite options\n([\s\S]*?)(?=^## |$(?![\s\S]))/m.exec(before);
  if (ownSection) {
    own = parseOptionRows(ownSection[1]);
    before = before.replace(ownSection[0], '');
  }
  let body = before;
  for (const part of parts) {
    let text = renderSpec(part).text.replace(FRONTMATTER_RE, '').trim();
    if (part.unwrap) text = text.replace(/^#{2,} .*\n+/, '');
    if (part.heading === 'Options' && own.length > 0) text = mergeOptions(text, own, page.into);
    body += `## ${part.heading}\n\n${demoteHeadings(text)}\n\n`;
  }
  body += authored(page.after);
  const frontmatter = `---\ntitle: ${JSON.stringify(page.title)}\ndescription: ${JSON.stringify(page.description)}\n---\n\n`;
  const first = parts[0];
  const sourcePath = first ? renderSpec(first).sourcePath : path.join(PARTS_DIR, page.before ?? '');
  return writePage(to, frontmatter + body.trimEnd() + '\n', first?.product ?? 'gdtidy', sourcePath);
}

/** An option of gdsuite: the tool's options it replaces, then its cells. */
type OptionRow = { option: string; replaces: string[]; fallback: string; cells: Record<string, string> };

/**
 * Rows of a table `| Option | Replaces | Default | Description |`: `Replaces`
 * names the tool's options this one stands for (`--root`), as gdsuite passes
 * them itself.
 */
function parseOptionRows(text: string): OptionRow[] {
  const lines = text.split('\n').filter((line) => line.startsWith('|'));
  const header = splitRow(lines[0]).map((cell) => cell.toLowerCase());
  return lines.slice(2).map((line) => {
    const cells = Object.fromEntries(splitRow(line).map((cell, at) => [header[at], cell]));
    const flags = (cell = '') => [...cell.matchAll(/`(-[^`\s]+)/g)].map((match) => match[1]);
    const description = cells.description ?? '';
    const fallback = cells.default ? `${description}. Default: ${cells.default}` : description;
    return { option: cells.option, replaces: flags(cells.replaces), fallback, cells };
  });
}

function splitRow(line: string): string[] {
  return line
    .trim()
    .replace(/^\|/, '')
    .replace(/\|$/, '')
    .split(/(?<!\\)\|/)
    .map((cell) => cell.trim());
}

/**
 * The tool's options with gdsuite's in them: a row of the tool's that one of
 * gdsuite's replaces becomes gdsuite's, and the others go at the end of the
 * table under `into` (a heading), or of the first table.
 */
function mergeOptions(text: string, own: OptionRow[], into?: string): string {
  const lines = text.split('\n');
  const flagOf = (line: string) => /^\|\s*`(-[^`\s,]+)/.exec(line)?.[1];
  const tables: { header: string[]; start: number; end: number; heading: string }[] = [];
  let heading = '';
  let inFence = false;
  for (let at = 0; at < lines.length; at += 1) {
    if (lines[at].startsWith('```')) inFence = !inFence;
    if (inFence) continue;
    if (/^#+ /.test(lines[at])) heading = lines[at].replace(/^#+ /, '');
    if (lines[at].startsWith('|') && lines[at + 1]?.startsWith('|') && /^\|[\s:|-]+\|$/.test(lines[at + 1])) {
      let end = at + 2;
      while (lines[end]?.startsWith('|')) end += 1;
      tables.push({ header: splitRow(lines[at]).map((cell) => cell.toLowerCase()), start: at, end, heading });
      at = end - 1;
    }
  }
  const optionTables = tables.filter((table) => ['flag', 'option'].includes(table.header[0]));
  if (optionTables.length === 0) throw new Error('no table of options to add gdsuite\'s to');
  const rowFor = (header: string[], row: OptionRow) =>
    '| ' +
    header
      .map((name, at) =>
        at === 0 ? row.option : name === 'description' ? (header.includes('default') ? row.cells.description : row.fallback) : row.cells[name] || '—',
      )
      .join(' | ') +
    ' |';
  const target = optionTables.find((table) => into && table.heading === into) ?? optionTables[0];
  const added: string[] = [];
  for (const row of own) {
    const names = [flagOf(`| ${row.option}`), ...row.replaces];
    let replaced = false;
    for (const table of optionTables) {
      for (let at = table.start + 2; at < table.end; at += 1) {
        if (names.includes(flagOf(lines[at]))) {
          lines[at] = replaced ? '' : rowFor(table.header, row);
          replaced = true;
        }
      }
    }
    if (!replaced) added.push(rowFor(target.header, row));
  }
  lines.splice(target.end, 0, ...added);
  // In the examples too, a tool's option gdsuite replaces is gdsuite's.
  const rename = (code: string) =>
    own.reduce((text, row) => {
      const name = flagOf(`| ${row.option}`) ?? '';
      return row.replaces
        .filter((flag) => flag !== name)
        .reduce((done, flag) => done.replace(new RegExp(`(?<![\\w-])${flag}(?![\\w-])`, 'g'), name), text);
    }, code);
  const renamed = mapOutsideFences(lines.join('\n'), rename, (outside) =>
    outside.replace(INLINE_CODE_RE, (_match, code) => `\`${rename(code)}\``),
  ).split('\n');
  return renamed
    .filter((line, at) => line !== '' || !renamed[at - 1]?.startsWith('|') || !renamed[at + 1]?.startsWith('|'))
    .join('\n');
}

/** Each heading outside code blocks one level down: `## a` becomes `### a`. */
function demoteHeadings(text: string): string {
  return mapOutsideFences(text, (fence) => fence, (outside) => outside.replace(/^(#{2,5}) /gm, '#$1 '));
}

function writePage(to: string, text: string, product: ProductId, sourcePath: string): ImportedDocPage {
  const outputPath = path.join(GENERATED_CONTENT_DIR, `${to}.mdx`);
  if (fs.existsSync(outputPath)) {
    throw new Error(`${to} is both an authored page and imported`);
  }
  fs.mkdirSync(path.dirname(outputPath), { recursive: true });
  fs.writeFileSync(outputPath, text);
  const { title, description } = parseFrontmatter(text);
  return { product, sourcePath, outputPath, route: `/${to}`, title, description };
}

/** A tool's page, or the part of it a spec takes, rewritten for the portal. */
function renderSpec(spec: ImportSpec): { sourcePath: string; text: string } {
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

  let rewritten = original;
  if (spec.sections) rewritten = keepSections(rewritten, spec.sections, spec.intro ?? false);
  if (spec.description) rewritten = replaceDescription(rewritten, spec.description);
  rewritten = rewriteImportedPage(source, rewritten, routeFor(source));
  rewritten = rewriteCommands(source, rewritten);
  rewritten = rewriteSettings(source, rewritten);
  if (spec.to === 'reference/lint-rules') rewritten = addLintExamples(rewritten);
  return { sourcePath, text: rewritten };
}

/** Where a page of a tool lives: in the portal when imported, else on the tool's site. */
/** Links of imported pages to pages GDSuite doesn't import. */
const unresolved: string[] = [];

function routeFor(source: ProductDocsSource): (pageId: string, hash?: string) => string {
  const specs = importSpecs.filter((spec) => spec.product === source.id);
  return (pageId, hash = '') => {
    const candidates = specs.filter((spec) => spec.page === pageId);
    // A page split in two: the part that has the section the link points at.
    const anchor = hash.replace(/^#/, '');
    const spec =
      candidates.find((spec) => spec.sections?.some((name) => slug(name) === anchor)) ??
      candidates[0];
    if (!spec) {
      // The tools have no docs site of their own: every page linked to must
      // be one GDSuite imports.
      unresolved.push(`${source.id} links to ${pageId}${hash}, which GDSuite doesn't import`);
      return `/${pageId}`;
    }
    return `/${spec.to}`;
  };
}

/** Each rule's example at the end of its section: file-name has none, as it is about the file. */
function addLintExamples(text: string): string {
  const rules = [...text.matchAll(/^\| \[`([\w-]+)`\]/gm)].map((match) => match[1]);
  return splitOutsideFences(text, /^## (.+)$/m)
    .map((part) =>
      part.heading && part.heading !== 'file-name' && rules.includes(part.heading)
        ? `${part.text.trimEnd()}\n\n<ProblemExample kind="lint" id="${part.heading}" />\n\n`
        : part.text,
    )
    .join('');
}

/** The anchor Fumadocs gives a heading. */
function slug(heading: string): string {
  return heading
    .toLowerCase()
    .replace(/[^a-z0-9\s-]/g, '')
    .trim()
    .replace(/\s+/g, '-');
}

/**
 * Only the `## ` sections named in `sections`, in the page's order, with the
 * text before the first section when `intro` is set.
 */
function keepSections(contents: string, sections: string[], intro: boolean): string {
  const frontmatter = contents.match(FRONTMATTER_RE)?.[0] ?? '';
  const body = contents.slice(frontmatter.length);
  const parts = splitOutsideFences(body, /^## (.+)$/m);
  const kept = parts.filter((part, index) =>
    index === 0 ? intro : sections.includes(part.heading ?? ''),
  );
  const missing = sections.filter((name) => !parts.some((part) => part.heading === name));
  if (missing.length > 0) throw new Error(`no section ${missing.join(', ')} to import`);
  return frontmatter + kept.map((part) => part.text).join('').replace(/^\n+/, '\n');
}

/** `text` cut before each line matching `heading` that is not in a code block. */
function splitOutsideFences(text: string, heading: RegExp): { heading?: string; text: string }[] {
  const parts: { heading?: string; text: string }[] = [{ text: '' }];
  let inFence = false;
  for (const line of text.split(/(?<=\n)/)) {
    if (line.startsWith('```')) inFence = !inFence;
    const match = inFence ? null : heading.exec(line);
    if (match) parts.push({ heading: match[1].trim(), text: '' });
    parts[parts.length - 1].text += line;
  }
  return parts;
}

function replaceDescription(contents: string, description: string): string {
  return contents.replace(FRONTMATTER_RE, (block) =>
    block.replace(/^description:.*$/m, `description: ${JSON.stringify(description)}`),
  );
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
 * inline code: `gdtest --filter x` becomes `gdsuite test --filter x`.
 */
function rewriteCommands(source: ProductDocsSource, contents: string): string {
  const rewriteLine = (line: string) => {
    for (const { tool, suite } of source.suiteCommand) {
      const pattern = `^(\\s*(?:\\$\\s+)?)(${tool.replace(/ /g, '\\s+')})(?=\\s|$)(.*)$`;
      const match = new RegExp(pattern).exec(line);
      if (!match) continue;
      const [, indent, command, tail] = match;
      // `gdtidy fmt   # format everything`: a comment is not an argument.
      const at = tail.search(/\s#/);
      const args = (at === -1 ? tail : tail.slice(0, at)).trim();
      const rewritten = args === '' ? suite.replace(/\s*--$/, '') : `${suite} ${args}`;
      if (at === -1) return `${indent}${rewritten}`;
      // The comment stays in the column of the others, which have arguments.
      const column = command.length + at + 1 + suite.length - tool.length;
      const pad = ' '.repeat(Math.max(1, column - rewritten.length));
      return `${indent}${rewritten}${pad}${tail.slice(at).trimStart()}`;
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
  route: (pageId: string, hash?: string) => string,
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
      return `](${route(pageId, hash)}${hash})`;
    },
  );

  // Links to portal pages that moved go to where they are now.
  const rewrittenPortal = rewrittenAbsolute.replace(
    PORTAL_LINK_RE,
    (_match, link) => `](${movedLink(link)})`,
  );

  return rewrittenPortal.replace(RELATIVE_DOC_LINK_RE, (match, target, hash = '') => {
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
    return `](${route(pageId, hash)}${hash})`;
  });
}

function resolveSnippetPath(source: ProductDocsSource, rawPath: string): string {
  const candidates = [
    path.resolve(source.repoRoot, rawPath),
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
