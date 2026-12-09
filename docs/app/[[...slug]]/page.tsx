import { DocsBody, DocsDescription, DocsPage, DocsTitle } from 'fumadocs-ui/page';
import { notFound } from 'next/navigation';
import { getMDXComponents } from '@/components/mdx';
import { source } from '@/lib/source';
import { VersionNotice } from '@/components/version-switcher';
import { MovedPage } from '@/components/moved-page';
import { movedPages } from '@/lib/docs/moved-pages';

export default async function Page(props: {
  params: Promise<{ slug?: string[] }>;
}) {
  const params = await props.params;
  const page = source.getPage(params.slug);
  if (!page) {
    const movedTo = movedPages[params.slug?.join('/') ?? ''];
    if (movedTo) return <MovedPage to={movedTo} />;
    notFound();
  }

  const MDX = page.data.body;

  return (
    <DocsPage toc={page.data.toc} full={page.data.full}>
      <VersionNotice />
      <DocsTitle>{page.data.title}</DocsTitle>
      <DocsDescription>{page.data.description}</DocsDescription>
      <DocsBody>
        <MDX components={getMDXComponents()} />
      </DocsBody>
    </DocsPage>
  );
}

export function generateStaticParams() {
  // The old addresses of pages that moved stay, as redirects.
  const moved = Object.keys(movedPages).map((route) => ({ slug: route.split('/') }));
  return [...source.generateParams(), ...moved];
}

export async function generateMetadata(props: {
  params: Promise<{ slug?: string[] }>;
}) {
  const params = await props.params;
  const page = source.getPage(params.slug);
  if (!page) {
    if (movedPages[params.slug?.join('/') ?? '']) return { title: 'Moved', robots: { index: false } };
    notFound();
  }

  return {
    title: page.data.title,
    description: page.data.description,
  };
}
