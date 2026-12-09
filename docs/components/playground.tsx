'use client';

import { useEffect, useRef, useState } from 'react';

/** What the playground's WebAssembly module returns for a script. */
type Result = {
  errors: { line: number; column: number; message: string }[];
  warnings: { line: number; column: number; code: string; message: string }[];
  inferred: { line: number; column: number; name: string; type: string }[];
  lint: {
    line: number;
    column: number;
    rule: string;
    message: string;
    severity: string;
  }[];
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

function call<T>(exports: Exports, request: unknown): T {
  const input = new TextEncoder().encode(JSON.stringify(request));
  const pointer = exports.alloc(input.length);
  new Uint8Array(exports.memory.buffer, pointer, input.length).set(input);
  const output = exports.run(pointer, input.length);
  const bytes = new Uint8Array(exports.memory.buffer, output, exports.result_len());
  return JSON.parse(new TextDecoder().decode(bytes)) as T;
}

export type GodotVersion = '4.6' | '4.7';
/** Warning levels the page sets: 0 ignore, 1 warn, 2 error. */
export type Levels = Record<string, number>;
/** What a playground starts with, and what a share link holds. */
export type PlaygroundState = {
  source: string;
  godot: GodotVersion;
  levels: Levels;
};

/** The part of a Playground URL after `#`: the state, as base64url JSON. */
export function encodeState(state: PlaygroundState): string {
  const bytes = new TextEncoder().encode(JSON.stringify({ s: state.source, g: state.godot, l: state.levels }));
  let binary = '';
  bytes.forEach((b) => (binary += String.fromCharCode(b)));
  return btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

export function decodeState(hash: string): PlaygroundState | null {
  try {
    const binary = atob(hash.replace(/^#/, '').replace(/-/g, '+').replace(/_/g, '/'));
    const bytes = Uint8Array.from(binary, (c) => c.charCodeAt(0));
    const data = JSON.parse(new TextDecoder().decode(bytes));
    if (typeof data.s !== 'string') return null;
    return {
      source: data.s,
      godot: data.g === '4.6' ? '4.6' : '4.7',
      levels: typeof data.l === 'object' && data.l ? data.l : {},
    };
  } catch {
    return null;
  }
}

/** The Playground page's URL for a state. */
export function playgroundUrl(state: PlaygroundState): string {
  return `${process.env.NEXT_PUBLIC_BASE_PATH ?? ''}/playground#${encodeState(state)}`;
}

const LEVEL_NAMES = ['Ignore', 'Warn', 'Error'];

/**
 * A GDScript editor that checks the script in the browser as you type:
 * gdanalyzer's errors and inferred types, gdtidy's lint and formatting, all
 * built as WebAssembly. Nothing is sent anywhere.
 */
export function Playground({
  initial,
  shareable = true,
  compact = false,
}: {
  /** The script and settings it starts with; a share link's, on the Playground page. */
  initial?: Partial<PlaygroundState>;
  /** Reads and writes the state in the URL's `#` (the Playground page). */
  shareable?: boolean;
  /** A small editor for an example in a page: fewer panels, an "Open in Playground" link. */
  compact?: boolean;
}) {
  const [source, setSource] = useState(initial?.source ?? SAMPLE);
  const [godot, setGodot] = useState<GodotVersion>(initial?.godot ?? '4.7');
  const [levels, setLevels] = useState<Levels>(initial?.levels ?? {});
  const [defaults, setDefaults] = useState<{ code: string; level: number }[]>([]);
  const [result, setResult] = useState<Result | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const exportsRef = useRef<Exports | null>(null);

  // A share link's state, once on the Playground page.
  useEffect(() => {
    if (!shareable) return;
    const shared = decodeState(window.location.hash);
    if (shared) {
      setSource(shared.source);
      setGodot(shared.godot);
      setLevels(shared.levels);
    }
  }, [shareable]);

  useEffect(() => {
    let cancelled = false;
    const timer = setTimeout(async () => {
      try {
        exportsRef.current ??= await loadModule();
        if (cancelled) return;
        if (defaults.length === 0) {
          setDefaults(
            call<{ warnings: { code: string; level: number }[] }>(exportsRef.current, { list_warnings: true }).warnings,
          );
        }
        setResult(call<Result>(exportsRef.current, { source, godot, levels }));
      } catch (error) {
        if (!cancelled) setFailure(String(error));
      }
    }, 150);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [source, godot, levels, defaults.length]);

  const allOn = defaults.length > 0 && defaults.every((w) => (levels[w.code] ?? w.level) !== 0);
  const preset =
    Object.keys(levels).length === 0
      ? 'defaults'
      : allOn && Object.values(levels).every((l) => l === 1)
        ? 'all'
        : 'custom';
  const setPreset = (value: string) => {
    if (value === 'defaults') setLevels({});
    if (value === 'all') setLevels(Object.fromEntries(defaults.map((w) => [w.code, 1])));
  };
  const share = async () => {
    const url = new URL(playgroundUrl({ source, godot, levels }), window.location.href).href;
    window.history.replaceState(null, '', url);
    // The link is in the address bar either way.
    await navigator.clipboard?.writeText(url).catch(() => {});
    setCopied(true);
    setTimeout(() => setCopied(false), 2000);
  };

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
          className={`${compact ? 'h-48' : 'h-[28rem]'} w-full resize-y rounded-lg border bg-fd-card p-3 font-mono text-sm [tab-size:4]`}
        />
        <div className="mt-2 flex flex-wrap items-center gap-3 text-sm">
          <label>
            Godot{' '}
            <select
              value={godot}
              onChange={(e) => setGodot(e.target.value as GodotVersion)}
              className="rounded border bg-fd-card px-1"
            >
              <option value="4.7">4.7</option>
              <option value="4.6">4.6</option>
            </select>
          </label>
          <label>
            Warnings{' '}
            <select
              value={preset}
              onChange={(e) => setPreset(e.target.value)}
              className="rounded border bg-fd-card px-1"
            >
              <option value="defaults">Godot&apos;s defaults</option>
              <option value="all">Every warning on</option>
              {preset === 'custom' && <option value="custom">Custom</option>}
            </select>
          </label>
          {compact ? (
            <a href={playgroundUrl({ source, godot, levels })} className="underline">
              Open in Playground
            </a>
          ) : (
            <button type="button" onClick={share} className="rounded border px-2 py-0.5">
              {copied ? 'Link copied' : 'Share link'}
            </button>
          )}
        </div>
        {!compact && defaults.length > 0 && (
          <details className="mt-2 text-sm">
            <summary className="cursor-pointer">
              Each warning&apos;s level (as in Project Settings → Debug → GDScript)
            </summary>
            <div className="mt-2 grid max-h-64 grid-cols-1 gap-1 overflow-auto sm:grid-cols-2">
              {defaults.map((w) => (
                <label key={w.code} className="flex items-center justify-between gap-2">
                  <code className="truncate text-xs">{w.code.toLowerCase()}</code>
                  <select
                    value={levels[w.code] ?? w.level}
                    onChange={(e) => {
                      const level = Number(e.target.value);
                      setLevels((old) => {
                        const next = { ...old };
                        if (level === w.level) delete next[w.code];
                        else next[w.code] = level;
                        return next;
                      });
                    }}
                    className="rounded border bg-fd-card px-1"
                  >
                    {LEVEL_NAMES.map((name, i) => (
                      <option key={name} value={i}>
                        {name}
                      </option>
                    ))}
                  </select>
                </label>
              ))}
            </div>
          </details>
        )}
      </div>
      <div className="min-w-0">
        {failure && <p className="text-sm text-red-600 dark:text-red-400">The playground could not start: {failure}</p>}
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
            <p className={heading}>Warnings (gdanalyzer, with these settings)</p>
            <ul className={list}>
              {result.warnings.length === 0 && <li>None.</li>}
              {result.warnings.map((w) => (
                <li key={`${w.line}:${w.column}:${w.code}`} className="text-amber-700 dark:text-amber-400">
                  Line {w.line}: {w.message} <code>{w.code}</code>
                </li>
              ))}
            </ul>
            {!compact && <p className={heading}>Inferred types (hover in an editor with gdsuite lsp)</p>}
            {!compact && (
              <ul className={list}>
                {result.inferred.length === 0 && <li>None.</li>}
                {result.inferred.map((d) => (
                  <li key={`${d.line}:${d.name}`}>
                    Line {d.line}:{' '}
                    <code>
                      {d.name}: {d.type}
                    </code>
                  </li>
                ))}
              </ul>
            )}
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
            {!compact && <p className={heading}>Formatted (gdtidy)</p>}
            {compact ? null : result.format_error ? (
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
