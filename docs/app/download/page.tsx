import type { Metadata } from 'next';
import { HomeLayout } from 'fumadocs-ui/layouts/home';
import { baseOptions } from '@/app/layout.config';
import { Download } from '@/components/download';
import { isWorkbench } from '@/lib/docs/site';

const name = isWorkbench ? 'GDSuite Workbench' : 'GDSuite';

export const metadata: Metadata = {
  title: { absolute: `Download ${name}` },
  description: `The latest version of ${name}, and the latest nightly when it is newer.`,
};

// Its own page, without the docs' sidebar, and not in their menu.
export default function Page() {
  return (
    <HomeLayout
      nav={{ title: name }}
      searchToggle={{ enabled: false }}
      links={[{ text: 'Docs', url: '/' }, ...(baseOptions.links ?? [])]}
    >
      <Download product={isWorkbench ? 'workbench' : 'gdsuite'} />
    </HomeLayout>
  );
}
