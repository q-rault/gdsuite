import { RootProvider } from 'fumadocs-ui/provider';
import { Space_Grotesk } from 'next/font/google';
import type { ReactNode } from 'react';
import { docsTitle, isWorkbench } from '@/lib/docs/site';
import './global.css';

const spaceGrotesk = Space_Grotesk({ subsets: ['latin'] });

export const metadata = {
  title: {
    template: `%s | ${docsTitle}`,
    default: isWorkbench ? docsTitle : 'GDSuite Docs | Suite-first Godot workflow',
  },
  description: isWorkbench
    ? 'Build GDSuite Workbench and edit your first Godot 4.8 project.'
    : 'Guide-first docs for gdsuite, gdtest, and gdhealth in one portal.',
};

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="en" className={spaceGrotesk.className} suppressHydrationWarning>
      <body className="site-body min-h-screen">
        <RootProvider
          search={{
            options: {
              type: 'static',
              api: `${process.env.NEXT_PUBLIC_BASE_PATH}/api/search.json`,
            },
          }}
        >
          {children}
        </RootProvider>
      </body>
    </html>
  );
}
