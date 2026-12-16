import type { Example } from '@/components/problem-view';

export type Diagnostic = {
  id: string;
  group: 'Lint' | 'Compile' | 'Health' | 'Godot';
  summary: string;
  status: string;
  link: string;
  fixable?: boolean;
  setting?: string;
  alias?: string;
  example?: Example;
};

const normalize = (value: string) => value.toLowerCase().replaceAll('_', '-');
export function filterDiagnostics(items: Diagnostic[], query: string, group: string, fix: boolean) {
  const terms = normalize(query.match(/\[([a-z0-9_-]+)\]/i)?.[1] ?? query).trim().split(/\s+/);
  const matches = items.filter(item => {
    const text = normalize([item.id, item.alias, item.summary, item.setting, item.status].join(' '));
    return (!fix || item.fixable) && terms.every(term => text.includes(term));
  });
  const visible = matches.filter(item => group === 'All' || group === item.group);
  return { matches, visible };
}
