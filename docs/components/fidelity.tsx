import type React from 'react';
import fs from 'node:fs';
import path from 'node:path';

/** gdanalyzer's docs/fidelity.json, written by its weekly benches. */
type Fidelity = {
  gdanalyzer: string;
  godot: string;
  date: string;
  corpus: { projects: number; scripts: number };
  errors: { godot: number; found: number; false: number };
  missed_errors: { message: string; count: number }[];
  warnings: { godot: number; found: number; false: number };
  missed_warnings: { code: string; count: number }[];
  mutations: {
    rounds: number;
    by_mutation: Record<string, Record<string, number>>;
    godot_errors: number;
    found: number;
    same_message: number;
    false: number;
  };
  /** What gdanalyzer types: where it doesn't, it checks nothing. Since 0.10. */
  types?: {
    expressions: number;
    expressions_typed: number;
    scripts: number;
    scripts_fully_typed: number;
  };
};

function readFidelity(): Fidelity | null {
  // The gdanalyzer checkout next to gdsuite's, at the version gdsuite builds in.
  const file = path.join(process.cwd(), '..', '..', 'gdanalyzer', 'docs', 'fidelity.json');
  return fs.existsSync(file) ? (JSON.parse(fs.readFileSync(file, 'utf8')) as Fidelity) : null;
}

const percent = (part: number, whole: number) => (whole ? `${((100 * part) / whole).toFixed(1)}%` : '–');
const n = (value: number) => value.toLocaleString('en-US');

const MUTATIONS: Record<string, React.ReactNode> = {
  'missing-method': (
    <>
      A method that doesn&apos;t exist (<code>x.movex()</code>)
    </>
  ),
  'undeclared-local': 'A misspelled local variable',
  'wrong-variable-type': (
    <>
      A variable of the wrong type (<code>var a: String = 1</code>)
    </>
  ),
  'wrong-return-type': 'A function’s return type changed',
  'argument-too-few': 'An argument too few',
  'argument-too-many': 'An argument too many',
  'wrong-argument-type': 'A string where a number is expected',
};

/** The numbers of gdanalyzer's benches against Godot. */
export function Fidelity() {
  const f = readFidelity();
  if (!f) {
    return (
      <p>
        These numbers come from gdanalyzer&apos;s <code>docs/fidelity.json</code>, which this build didn&apos;t find.
      </p>
    );
  }
  return (
    <>
      <p>
        Measured on {f.date}, gdanalyzer {f.gdanalyzer} against Godot {f.godot}, on {n(f.corpus.projects)} projects (
        {n(f.corpus.scripts)} scripts).
      </p>
      <table>
        <thead>
          <tr>
            <th />
            <th>Godot reports</th>
            <th>gdanalyzer finds</th>
            <th>Reported where Godot doesn&apos;t</th>
          </tr>
        </thead>
        <tbody>
          <tr>
            <td>Errors, in real projects</td>
            <td>{n(f.errors.godot)}</td>
            <td>
              {n(f.errors.found)} ({percent(f.errors.found, f.errors.godot)})
            </td>
            <td>{n(f.errors.false)}</td>
          </tr>
          <tr>
            <td>Warnings, every one on</td>
            <td>{n(f.warnings.godot)}</td>
            <td>
              {n(f.warnings.found)} ({percent(f.warnings.found, f.warnings.godot)})
            </td>
            <td>{n(f.warnings.false)}</td>
          </tr>
          <tr>
            <td>Errors, on lines with a mistake put in</td>
            <td>{n(f.mutations.godot_errors)}</td>
            <td>
              {n(f.mutations.found)} ({percent(f.mutations.found, f.mutations.godot_errors)})
            </td>
            <td>{n(f.mutations.false)}</td>
          </tr>
        </tbody>
      </table>
      {f.types && (
        <>
          <h3>What it types</h3>
          <p>
            Where gdanalyzer doesn&apos;t know an expression&apos;s type, it checks nothing that involves it, rather than
            guess. It types {percent(f.types.expressions_typed, f.types.expressions)} of the corpus&apos;s{' '}
            {n(f.types.expressions)} expressions, and every expression of{' '}
            {n(f.types.scripts_fully_typed)} of its {n(f.types.scripts)} scripts (
            {percent(f.types.scripts_fully_typed, f.types.scripts)}): those, <code>gdcompile --hybrid</code> checks
            without Godot.
          </p>
        </>
      )}
      <h3>By kind of mistake</h3>
      <table>
        <thead>
          <tr>
            <th>Mistake put in</th>
            <th>Godot rejects</th>
            <th>gdanalyzer finds</th>
          </tr>
        </thead>
        <tbody>
          {Object.entries(f.mutations.by_mutation).map(([kind, c]) => {
            const found = (c['same message'] ?? 0) + (c['other message'] ?? 0);
            const godot = found + (c.missed ?? 0);
            return (
              <tr key={kind}>
                <td>{MUTATIONS[kind] ?? kind}</td>
                <td>{n(godot)}</td>
                <td>
                  {n(found)} ({percent(found, godot)})
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
      {(f.missed_errors.length > 0 || f.missed_warnings.length > 0) && (
        <>
          <h3>What it misses most</h3>
          <ul>
            {f.missed_errors.map((m) => (
              <li key={m.message}>
                {n(m.count)} × <code>{m.message}</code>
              </li>
            ))}
            {f.missed_warnings.map((m) => (
              <li key={m.code}>
                {n(m.count)} × the{' '}
                <a href={`${process.env.NEXT_PUBLIC_BASE_PATH ?? ''}/reference/warnings#${m.code}`}>{m.code}</a> warning
              </li>
            ))}
          </ul>
        </>
      )}
    </>
  );
}
