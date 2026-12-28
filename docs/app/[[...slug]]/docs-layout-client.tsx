'use client';

import { DocsLayout } from 'fumadocs-ui/layouts/docs';
import type { BaseLayoutProps } from 'fumadocs-ui/layouts/shared';
import type * as PageTree from 'fumadocs-core/page-tree';
import type { ReactNode } from 'react';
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
  showVersions: boolean;
};

export function DocsLayoutClient({ tree, children, showVersions, ...props }: Props) {
  return (
    <>
      <SidebarScrollPreserver />
      <DocsLayout
        tree={tree}
        {...props}
        sidebar={{
          tabs: false,
          banner: showVersions ? <VersionSwitcher /> : undefined,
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
