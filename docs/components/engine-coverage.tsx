import fs from 'node:fs';
import path from 'node:path';

type Count = { passed: number; total: number };

/** engine/conformance/coverage.json, written by coverage.py next to it. */
type Coverage = {
  engine: string;
  godot: string;
  projects: number;
  gdscript_tests: ({ suite: string } & Count)[];
  language: { group: string; name: string; passed: boolean }[];
  nodes: { loaded: string[]; total: number };
  api: {
    areas: { area: string; classes: number; classes_used: number; members: number; members_verified: number }[];
    builtin_methods: Count;
    functions: Count;
  };
};

const SUITES: Record<string, string> = {
  'parser/features': 'Syntax',
  'analyzer/features': 'Types and name resolution',
  'runtime/features': 'Execution',
  'runtime/errors': 'Runtime errors',
};

function readCoverage(): Coverage {
  const file = path.join(process.cwd(), '..', 'engine', 'conformance', 'coverage.json');
  return JSON.parse(fs.readFileSync(file, 'utf8')) as Coverage;
}

const n = (value: number) => value.toLocaleString('en-US');
const sum = (values: number[]) => values.reduce((a, b) => a + b, 0);

function percent({ passed, total }: Count) {
  const value = (100 * passed) / total;
  return value > 0 && value < 0.1 ? '<0.1%' : `${value.toFixed(1)}%`;
}

function Bar(count: Count) {
  return (
    <span className="flex items-center gap-2">
      <span aria-hidden className="h-2 w-20 shrink-0 overflow-hidden rounded-full bg-fd-muted">
        <span
          className="block h-full rounded-full bg-fd-primary"
          style={{ width: `${(100 * count.passed) / count.total}%` }}
        />
      </span>
      <span className="tabular-nums">{percent(count)}</span>
    </span>
  );
}

function Rows({ head, rows }: { head: string; rows: [string, Count][] }) {
  return (
    <table>
      <thead>
        <tr>
          <th>{head}</th>
          <th>Matches Godot</th>
          <th>Coverage</th>
        </tr>
      </thead>
      <tbody>
        {rows.map(([name, count]) => (
          <tr key={name}>
            <td>{name}</td>
            <td className="tabular-nums">
              {n(count.passed)} of {n(count.total)}
            </td>
            <td>
              <Bar {...count} />
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function totals(c: Coverage) {
  return {
    tests: { passed: sum(c.gdscript_tests.map((s) => s.passed)), total: sum(c.gdscript_tests.map((s) => s.total)) },
    language: { passed: c.language.filter((l) => l.passed).length, total: c.language.length },
    nodes: { passed: c.nodes.loaded.length, total: c.nodes.total },
    members: {
      passed: sum(c.api.areas.map((a) => a.members_verified)),
      total: sum(c.api.areas.map((a) => a.members)),
    },
  };
}

/** The four numbers that sum up how much of Godot the engine covers. */
export function EngineCoverageSummary() {
  const c = readCoverage();
  const t = totals(c);
  return (
    <>
      <p>
        GDSuite Engine {c.engine} against Godot {c.godot.split('.official')[0]}.
      </p>
      <Rows
        head="Part of Godot"
        rows={[
          ["Godot's own GDScript tests", t.tests],
          ['GDScript features', t.language],
          ['Node types a scene can use', t.nodes],
          ['Engine API (methods, properties, signals)', t.members],
        ]}
      />
    </>
  );
}

export function EngineGdscriptTests() {
  const c = readCoverage();
  return <Rows head="Godot's tests" rows={c.gdscript_tests.map((s) => [SUITES[s.suite] ?? s.suite, s])} />;
}

export function EngineLanguage() {
  const { language } = readCoverage();
  const names = (group: string, passed: boolean) =>
    language.filter((l) => l.group === group && l.passed === passed).map((l) => l.name).join(', ') || '–';
  return (
    <table>
      <thead>
        <tr>
          <th>GDScript</th>
          <th>Works</th>
          <th>Not yet</th>
        </tr>
      </thead>
      <tbody>
        {[...new Set(language.map((l) => l.group))].map((group) => (
          <tr key={group}>
            <td>{group}</td>
            <td>{names(group, true)}</td>
            <td>{names(group, false)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

export function EngineApi() {
  const { api, nodes } = readCoverage();
  return (
    <>
      <Rows
        head="Area"
        rows={[
          ...api.areas.map((a): [string, Count] => [a.area, { passed: a.members_verified, total: a.members }]),
          ['Methods of built-in types', api.builtin_methods],
          ['Global functions', api.functions],
        ]}
      />
      <p>
        A scene can use {nodes.loaded.length} of Godot&apos;s {nodes.total} node types:{' '}
        {nodes.loaded.map((name, i) => (
          <span key={name}>
            {i > 0 && ', '}
            <code>{name}</code>
          </span>
        ))}
        .
      </p>
    </>
  );
}

export function EngineProjects() {
  return <>{readCoverage().projects}</>;
}
