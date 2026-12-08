'use client';

import { useEffect, useRef, useState } from 'react';

/** What the playground's WebAssembly module returns for a script. */
type Result = {
  errors: { line: number; column: number; message: string }[];
  inferred: { line: number; column: number; name: string; type: string }[];
  lint: { line: number; column: number; rule: string; message: string; severity: string }[];
  lint_error: string | null;
  formatted: string | null;
  format_error: string | null;
};

type Exports = {
  memory: WebAssembly.Memory;
  alloc(len: number): number;
  run(pointer: number, len: number): number;
  result_len(): number;
};

const SAMPLE = `extends CharacterBody2D

signal died
const MAX_HEALTH=100
var health=MAX_HEALTH
var speed := 200.0


func takeDamage(amount:int)->void:
    health=max(health-amount,0)
    if health==0:
        died.emit()


func _physics_process(delta: float) -> void:
    var direction = Input.get_vector("left", "right", "up", "down")
    velocity = direction * speed
    var label: int = "moving"
    move_and_slide()
`;

let modulePromise: Promise<Exports> | null = null;

function loadModule(): Promise<Exports> {
  modulePromise ??= (async () => {
    const url = `${process.env.NEXT_PUBLIC_BASE_PATH ?? ''}/playground.wasm`;
    const response = await fetch(url);
    if (!response.ok) throw new Error(`could not load ${url} (${response.status})`);
    const { instance } = await WebAssembly.instantiate(await response.arrayBuffer(), {});
    return instance.exports as unknown as Exports;
  })();
  return modulePromise;
}

function check(exports: Exports, source: string): Result {
  const input = new TextEncoder().encode(source);
  const pointer = exports.alloc(input.length);
  new Uint8Array(exports.memory.buffer, pointer, input.length).set(input);
  const output = exports.run(pointer, input.length);
  const bytes = new Uint8Array(exports.memory.buffer, output, exports.result_len());
  return JSON.parse(new TextDecoder().decode(bytes)) as Result;
}

/**
 * A GDScript editor that checks the script in the browser as you type:
 * gdanalyzer's errors and inferred types, gdtidy's lint and formatting, all
 * built as WebAssembly. Nothing is sent anywhere.
 */
export function Playground() {
  const [source, setSource] = useState(SAMPLE);
  const [result, setResult] = useState<Result | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const exportsRef = useRef<Exports | null>(null);

  useEffect(() => {
    let cancelled = false;
    const timer = setTimeout(async () => {
      try {
        exportsRef.current ??= await loadModule();
        if (!cancelled) setResult(check(exportsRef.current, source));
      } catch (error) {
        if (!cancelled) setFailure(String(error));
      }
    }, 150);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [source]);

  const heading = 'mb-1.5 mt-4 text-sm font-medium text-fd-muted-foreground';
  const list = 'm-0 list-none space-y-1 p-0 text-sm';
  return (
    <div className="not-prose my-6 grid gap-4 lg:grid-cols-2">
      <div className="min-w-0">
        <p className={heading}>Your script</p>
        <textarea
          aria-label="GDScript"
          spellCheck={false}
          value={source}
          onChange={(event) => setSource(event.target.value)}
          onKeyDown={(event) => {
            // Tab indents, as in Godot's editor.
            if (event.key !== 'Tab') return;
            event.preventDefault();
            const area = event.currentTarget;
            const { selectionStart: start, selectionEnd: end } = area;
            setSource(source.slice(0, start) + '\t' + source.slice(end));
            requestAnimationFrame(() => area.setSelectionRange(start + 1, start + 1));
          }}
          className="h-[28rem] w-full resize-y rounded-lg border bg-fd-card p-3 font-mono text-sm [tab-size:4]"
        />
      </div>
      <div className="min-w-0">
        {failure && <p className="text-sm text-red-600">The playground could not start: {failure}</p>}
        {!result && !failure && <p className={heading}>Loading…</p>}
        {result && (
          <>
            <p className={heading}>Errors (gdanalyzer, as Godot reports them)</p>
            <ul className={list}>
              {result.errors.length === 0 && <li>None.</li>}
              {result.errors.map((e) => (
                <li key={`${e.line}:${e.message}`} className="text-red-600 dark:text-red-400">
                  Line {e.line}: {e.message}
                </li>
              ))}
            </ul>
            <p className={heading}>Inferred types (hover in an editor with gdsuite lsp)</p>
            <ul className={list}>
              {result.inferred.length === 0 && <li>None.</li>}
              {result.inferred.map((d) => (
                <li key={`${d.line}:${d.name}`}>
                  Line {d.line}: <code>{d.name}: {d.type}</code>
                </li>
              ))}
            </ul>
            <p className={heading}>Lint (gdtidy)</p>
            <ul className={list}>
              {result.lint_error && <li>Not linted: {result.lint_error}</li>}
              {!result.lint_error && result.lint.length === 0 && <li>None.</li>}
              {result.lint.map((d) => (
                <li key={`${d.line}:${d.column}:${d.rule}`}>
                  Line {d.line}: {d.message} <code>{d.rule}</code>
                </li>
              ))}
            </ul>
            <p className={heading}>Formatted (gdtidy)</p>
            {result.format_error ? (
              <p className="text-sm">Not formatted: {result.format_error}</p>
            ) : (
              <pre className="max-h-[28rem] overflow-auto rounded-lg border bg-fd-card p-3 text-sm [tab-size:4]">
                {result.formatted}
              </pre>
            )}
          </>
        )}
      </div>
    </div>
  );
}
