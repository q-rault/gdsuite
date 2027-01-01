import { DocsBody, DocsDescription, DocsPage, DocsTitle } from 'fumadocs-ui/page';
import { notFound } from 'next/navigation';
import { getMDXComponents } from '@/components/mdx';
import { source } from '@/lib/source';
import { isWorkbench } from '@/lib/docs/site';
import { VersionNotice } from '@/components/version-switcher';
import { MovedPage } from '@/components/moved-page';
import { movedPages } from '@/lib/docs/moved-pages';
import editSources from '@/.generated/edit-sources.json';

export default async function Page(props: {
  params: Promise<{ slug?: string[] }>;
}) {
  const params = await props.params;
  const page = source.getPage(params.slug);
  if (!page) {
    const movedTo = !isWorkbench && movedPages[params.slug?.join('/') ?? ''];
    if (movedTo) return <MovedPage to={movedTo} />;
    notFound();
  }

  const MDX = page.data.body;
  // Link imported pages to their sources in crates/<tool>/docs.
  const route = params.slug?.join('/') ?? '';
  const imported = (editSources as Record<string, { repo: string; path: string }>)[route];
  const content = isWorkbench ? 'workbench' : 'docs';
  const edit = imported ?? { repo: 'gdsuite', path: `docs/content/${content}/${page.path}` };

  return (
    <DocsPage
      toc={page.data.toc}
      full={page.data.full}
      editOnGithub={{ owner: 'q-rault', repo: edit.repo, sha: 'main', path: edit.path }}
    >
      {!isWorkbench && <VersionNotice />}
      {/* The download page draws its own title. */}
      {route !== 'download' && <DocsTitle>{page.data.title}</DocsTitle>}
      {route !== 'download' && <DocsDescription>{page.data.description}</DocsDescription>}
      <DocsBody>
        <MDX components={getMDXComponents()} />
      </DocsBody>
    </DocsPage>
  );
}

export function generateStaticParams() {
  // The old addresses of pages that moved stay, as redirects.
  const moved = isWorkbench ? [] : Object.keys(movedPages).map((route) => ({ slug: route.split('/') }));
  return [...source.generateParams(), ...moved];
}

export async function generateMetadata(props: {
  params: Promise<{ slug?: string[] }>;
}) {
  const params = await props.params;
  const page = source.getPage(params.slug);
  if (!page) {
    if (!isWorkbench && movedPages[params.slug?.join('/') ?? '']) {
      return { title: 'Moved', robots: { index: false } };
    }
    notFound();
  }

  return {
    title: page.data.title,
    description: page.data.description,
  };
}
