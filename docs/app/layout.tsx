import { RootProvider } from 'fumadocs-ui/provider';
import { Space_Grotesk } from 'next/font/google';
import type { ReactNode } from 'react';
import './global.css';

const spaceGrotesk = Space_Grotesk({ subsets: ['latin'] });

export const metadata = {
  title: {
    template: '%s | GDSuite Docs',
    default: 'GDSuite Docs | Suite-first Godot workflow',
  },
  description:
    'Guide-first docs for gdsuite, gdtest, and gdhealth in one portal.',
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
