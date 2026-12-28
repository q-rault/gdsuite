'use client';

import { DocsLayout } from 'fumadocs-ui/layouts/docs';
import type { BaseLayoutProps } from 'fumadocs-ui/layouts/shared';
import type * as PageTree from 'fumadocs-core/page-tree';
import type { ReactNode } from 'react';
import { usePathname } from 'next/navigation';
import { SidebarScrollPreserver } from './sidebar-scroll-preserver';
import { SidebarItem } from 'fumadocs-ui/components/layout/sidebar';
import { VersionSwitcher } from '@/components/version-switcher';

type StaticFolderProps = {
  item: PageTree.Folder;
  level: number;
  children: ReactNode;
};

// A folder is always open: its index page, then its pages indented under
// it, so "Check your code" shows the steps it runs.
function StaticFolder({ item, children }: StaticFolderProps) {
  return (
    <>
      {item.index ? (
        <SidebarItem
          href={item.index.url}
          icon={item.index.icon ?? item.icon}
          className="py-1.5"
        >
          {item.index.name}
        </SidebarItem>
      ) : (
        <p className="px-2 py-1.5 text-sm font-medium text-fd-foreground">{item.name}</p>
      )}
      <div className="ms-3 border-s border-fd-border ps-1">{children}</div>
    </>
  );
}

function CompactItem({ item }: { item: PageTree.Item }) {
  return (
    <SidebarItem
      href={item.url}
      external={item.external}
      icon={item.icon}
      className="py-1.5"
    >
      {item.name}
    </SidebarItem>
  );
}

type Props = BaseLayoutProps & {
  tree: PageTree.Root;
  children: ReactNode;
};

export function DocsLayoutClient({ tree, children, ...props }: Props) {
  const pathname = usePathname();
  const workbenchPath = '/workbench';
  const workbench = tree.children.find(
    (item): item is PageTree.Folder =>
      item.type === 'folder' && item.index?.url === workbenchPath,
  );
  const inWorkbench = workbench &&
    (pathname === workbenchPath || pathname.startsWith(`${workbenchPath}/`));
  const sidebarTree = inWorkbench
    ? { ...tree, children: [workbench] }
    : { ...tree, children: tree.children.filter((item) => item !== workbench) };

  return (
    <>
      <SidebarScrollPreserver />
      <DocsLayout
        tree={sidebarTree}
        {...props}
        nav={inWorkbench ? { ...props.nav, title: 'Workbench Docs', url: workbenchPath } : props.nav}
        links={[
          ...(workbench ? [{
            text: inWorkbench ? 'GDSuite Docs' : 'Workbench Docs',
            url: inWorkbench ? '/' : workbenchPath,
          }] : []),
          ...(props.links ?? []),
        ]}
        sidebar={{
          tabs: false,
          banner: <VersionSwitcher />,
          defaultOpenLevel: Number.POSITIVE_INFINITY,
          components: {
            Folder: StaticFolder,
            Item: CompactItem,
          },
        }}
      >
        {children}
      </DocsLayout>
    </>
  );
}
