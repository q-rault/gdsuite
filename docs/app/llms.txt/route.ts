import { llmsIndex } from '@/lib/llms';

// Written once at build time, like the search index.
export const dynamic = 'force-static';

export function GET() {
  return new Response(llmsIndex(), { headers: { 'Content-Type': 'text/plain; charset=utf-8' } });
}
