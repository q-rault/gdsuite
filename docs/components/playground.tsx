'use client';

import { useEffect, useRef, useState } from 'react';
import { GODOT_COLORS as C, highlight } from '@/components/gdscript-highlight';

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
  /** The script after `gdsuite lint --fix`, when it changes something. */
  fixed: string | null;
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

export type GodotVersion = '4.6' | '4.7' | '4.8';
/** Warning levels the page sets: 0 ignore, 1 warn, 2 error. */
export type Levels = Record<string, number>;
/** What a playground starts with, and what a share link holds. */
export type PlaygroundState = {
  source: string;
  godot: GodotVersion;
  levels: Levels;
  /** The `[lint]` and `[fmt]` sections of a gdsuite.toml. */
  settings?: string;
};

/** The part of a Playground URL after `#`: the state, as base64url JSON. */
export function encodeState(state: PlaygroundState): string {
  const bytes = new TextEncoder().encode(
    JSON.stringify({ s: state.source, g: state.godot, l: state.levels, t: state.settings || undefined }),
  );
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
      godot: data.g === '4.6' || data.g === '4.7' ? data.g : '4.8',
      levels: typeof data.l === 'object' && data.l ? data.l : {},
      settings: typeof data.t === 'string' ? data.t : '',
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

/** The editor's line height, in pixels: the margin and the text follow it. */
const LINE_HEIGHT = 20;

export type PanelTab = 'errors' | 'warnings' | 'lint' | 'formatted' | 'types';

/**
 * A GDScript editor that checks the script in the browser as you type:
 * gdanalyzer's errors and inferred types, gdtidy's lint and formatting, all
 * built as WebAssembly. Nothing is sent anywhere.
 */
export function Playground({
  initial,
  shareable = true,
  compact = false,
  firstTab = null,
  answer,
}: {
  /** The script and settings it starts with; a share link's, on the Playground page. */
  initial?: Partial<PlaygroundState>;
  /** Reads and writes the state in the URL's `#` (the Playground page). */
  shareable?: boolean;
  /** A small editor for an example in a page: fewer panels, an "Open in Playground" link. */
  compact?: boolean;
  /** The panel's tab at first, rather than the first one with a finding. */
  firstTab?: PanelTab | null;
  /** The example's corrected script, for a "Show the solution" button. */
  answer?: string;
}) {
  const [source, setSource] = useState(initial?.source ?? SAMPLE);
  const [godot, setGodot] = useState<GodotVersion>(initial?.godot ?? '4.8');
  const [levels, setLevels] = useState<Levels>(initial?.levels ?? {});
  const [settings, setSettings] = useState(initial?.settings ?? '');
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
      setSettings(shared.settings ?? '');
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
        setResult(call<Result>(exportsRef.current, { source, godot, levels, settings }));
      } catch (error) {
        if (!cancelled) setFailure(String(error));
      }
    }, 150);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [source, godot, levels, settings, defaults.length]);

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
    const url = new URL(playgroundUrl({ source, godot, levels, settings }), window.location.href).href;
    window.history.replaceState(null, '', url);
    // The link is in the address bar either way.
    await navigator.clipboard?.writeText(url).catch(() => {});
    setCopied(true);
    setTimeout(() => setCopied(false), 2000);
  };

  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const [caretLine, setCaretLine] = useState(1);
  const [tab, setTab] = useState<PanelTab | null>(firstTab);

  const lines = source.split('\n');
  // The worst finding of each line, for its mark in the margin.
  const marks = new Map<number, 'error' | 'warning'>();
  for (const w of result?.warnings ?? []) marks.set(w.line, 'warning');
  for (const d of result?.lint ?? []) if (!marks.has(d.line)) marks.set(d.line, 'warning');
  for (const e of result?.errors ?? []) marks.set(e.line, 'error');
  const firstError = result?.errors[0];

  const tabs: { id: PanelTab; label: string; count?: number }[] = [
    { id: 'errors', label: 'Errors', count: result?.errors.length },
    { id: 'warnings', label: 'Warnings', count: result?.warnings.length },
    { id: 'lint', label: 'Lint', count: result?.lint.length },
    ...(compact
      ? []
      : [
          { id: 'formatted' as const, label: 'Formatted' },
          { id: 'types' as const, label: 'Inferred types', count: result?.inferred.length },
        ]),
  ];
  // Until one is picked, the panel shows the first tab with something in it.
  const shown: PanelTab =
    tab ?? (result?.errors.length ? 'errors' : result?.warnings.length ? 'warnings' : result?.lint.length ? 'lint' : 'errors');

  /** Puts the caret at the start of `line`, as clicking a problem in Godot does. */
  const goTo = (line: number) => {
    const area = textareaRef.current;
    if (!area) return;
    const offset = lines.slice(0, line - 1).reduce((sum, text) => sum + text.length + 1, 0);
    area.focus();
    area.setSelectionRange(offset, offset);
    setCaretLine(line);
    const scroller = area.closest('[data-scroller]');
    if (scroller) scroller.scrollTop = Math.max(0, (line - 4) * LINE_HEIGHT);
  };
  const updateCaret = (area: HTMLTextAreaElement) =>
    setCaretLine(area.value.slice(0, area.selectionStart).split('\n').length);

  const button = 'cursor-pointer rounded px-2 py-0.5';
  const row = 'flex cursor-pointer gap-3 px-3 py-0.5 hover:bg-white/5';
  const lineNumber = (line: number) => <span style={{ color: C.lineNumber }}>{line}</span>;
  const panel = (() => {
    if (failure) return <p className="px-3 py-1" style={{ color: C.error }}>The playground could not start: {failure}</p>;
    if (!result) return <p className="px-3 py-1" style={{ color: C.lineNumber }}>Loading…</p>;
    const none = <p className="px-3 py-1" style={{ color: C.lineNumber }}>None.</p>;
    switch (shown) {
      case 'errors':
        return result.errors.length === 0
          ? none
          : result.errors.map((e) => (
              <div key={`${e.line}:${e.message}`} className={row} onClick={() => goTo(e.line)}>
                {lineNumber(e.line)}
                <span style={{ color: C.error }}>{e.message}</span>
              </div>
            ));
      case 'warnings':
        return result.warnings.length === 0
          ? none
          : result.warnings.map((w) => (
              <div key={`${w.line}:${w.column}:${w.code}`} className={row} onClick={() => goTo(w.line)}>
                {lineNumber(w.line)}
                <span style={{ color: C.warning }}>{w.message}</span>
                <span className="ms-auto shrink-0" style={{ color: C.lineNumber }}>{w.code.toLowerCase()}</span>
              </div>
            ));
      case 'lint':
        if (result.lint_error) return <p className="px-3 py-1">Not linted: {result.lint_error}</p>;
        if (result.lint.length === 0) return none;
        return (
          <>
            {result.fixed !== null && (
              <div className="flex items-center gap-3 px-3 py-1" style={{ color: C.lineNumber }}>
                <button
                  type="button"
                  onClick={() => setSource(result.fixed ?? source)}
                  className={button}
                  style={{ background: C.border, color: C.text }}
                >
                  Apply fixes
                </button>
                as <code>gdsuite lint --fix</code> does.
              </div>
            )}
            {result.lint.map((d) => (
              <div key={`${d.line}:${d.column}:${d.rule}`} className={row} onClick={() => goTo(d.line)}>
                {lineNumber(d.line)}
                <span style={{ color: C.warning }}>{d.message}</span>
                <span className="ms-auto shrink-0" style={{ color: C.lineNumber }}>{d.rule}</span>
              </div>
            ))}
          </>
        );
      case 'formatted':
        return result.format_error ? (
          <p className="px-3 py-1">Not formatted: {result.format_error}</p>
        ) : (
          <div>
            <div className="flex items-center gap-3 px-3 py-1" style={{ color: C.lineNumber }}>
              {result.formatted === source ? 'Already formatted.' : 'What gdsuite fmt makes of it:'}
              {result.formatted !== null && result.formatted !== source && (
                <button
                  type="button"
                  onClick={() => setSource(result.formatted ?? source)}
                  className={button}
                  style={{ background: C.border, color: C.text }}
                >
                  Format the script
                </button>
              )}
            </div>
            <pre className="m-0 px-3 pb-2 [tab-size:4]">{highlight(result.formatted ?? '')}</pre>
          </div>
        );
      case 'types':
        return result.inferred.length === 0
          ? none
          : result.inferred.map((d) => (
              <div key={`${d.line}:${d.name}`} className={row} onClick={() => goTo(d.line)}>
                {lineNumber(d.line)}
                <span>
                  {d.name}: <span style={{ color: C.type }}>{d.type}</span>
                </span>
              </div>
            ));
    }
  })();

  const editorHeight = compact ? 'h-56' : 'h-[26rem]';
  return (
    <div className="not-prose my-6">
      <div
        className="overflow-hidden rounded-lg border font-mono text-[13px] shadow-sm"
        style={{ background: C.background, color: C.text, borderColor: C.border }}
      >
        {/* The script editor's tab, as in Godot. */}
        <div className="flex items-end gap-1 px-2 pt-1.5" style={{ background: C.panel }}>
          <span
            className="flex items-center gap-1.5 rounded-t-md px-3 py-1 font-sans text-xs"
            style={{ background: C.background }}
          >
            <svg viewBox="0 0 16 16" className="size-3.5" aria-hidden>
              <path fill={C.function} d="M3 2h7l3 3v9H3z" opacity=".35" />
              <path fill={C.function} d="M5 7h6v1.2H5zm0 2.5h6v1.2H5zm0 2.5h4v1.2H5z" />
            </svg>
            player.gd
          </span>
        </div>
        <div data-scroller className={`${editorHeight} overflow-auto`}>
          <div className="flex min-h-full min-w-full w-max">
            {/* Line numbers, with each line's worst finding. */}
            <div
              aria-hidden
              className="sticky left-0 z-10 select-none py-1 text-right"
              style={{ background: C.gutter, color: C.lineNumber }}
            >
              {lines.map((_, index) => {
                const line = index + 1;
                const mark = marks.get(line);
                return (
                  <div key={line} className="flex items-center gap-1 pe-3 ps-1" style={{ height: LINE_HEIGHT }}>
                    <span className="w-3 text-center text-[11px]" style={{ color: mark === 'error' ? C.error : C.warning }}>
                      {mark === 'error' ? '✕' : mark === 'warning' ? '⚠' : ''}
                    </span>
                    <span className="min-w-[2ch]" style={line === caretLine ? { color: C.text } : undefined}>
                      {line}
                    </span>
                  </div>
                );
              })}
            </div>
            <div className="relative grow py-1 ps-2">
              {/* The current line, and lines with an error, as Godot marks them. */}
              {lines.map((_, index) => {
                const line = index + 1;
                const background = marks.get(line) === 'error' ? C.errorLine : line === caretLine ? C.currentLine : null;
                return background ? (
                  <div
                    key={line}
                    aria-hidden
                    className="absolute inset-x-0"
                    style={{ top: 4 + index * LINE_HEIGHT, height: LINE_HEIGHT, background }}
                  />
                ) : null;
              })}
              <pre aria-hidden className="relative m-0 whitespace-pre pe-4 [tab-size:4]" style={{ lineHeight: `${LINE_HEIGHT}px` }}>
                {highlight(source)}
                {'\n'}
              </pre>
              <textarea
                ref={textareaRef}
                aria-label="GDScript"
                spellCheck={false}
                autoCapitalize="off"
                autoComplete="off"
                wrap="off"
                value={source}
                onChange={(event) => {
                  setSource(event.target.value);
                  updateCaret(event.target);
                }}
                onSelect={(event) => updateCaret(event.currentTarget)}
                onKeyDown={(event) => {
                  // Tab indents, as in Godot's editor.
                  if (event.key !== 'Tab') return;
                  event.preventDefault();
                  const area = event.currentTarget;
                  const { selectionStart: start, selectionEnd: end } = area;
                  setSource(source.slice(0, start) + '\t' + source.slice(end));
                  requestAnimationFrame(() => area.setSelectionRange(start + 1, start + 1));
                }}
                className="absolute inset-0 resize-none overflow-hidden border-0 bg-transparent py-1 ps-2 pe-4 font-mono text-[13px] text-transparent outline-none [tab-size:4]"
                style={{ lineHeight: `${LINE_HEIGHT}px`, caretColor: C.text }}
              />
            </div>
          </div>
        </div>
        {/* The status bar under the script: the first error, as Godot shows it. */}
        <div
          className="flex items-center gap-3 border-t px-3 py-1 font-sans text-xs"
          style={{ borderColor: C.border, background: C.panel }}
        >
          {firstError ? (
            <span className="truncate" style={{ color: C.error }}>
              Error at ({firstError.line}, {firstError.column}): {firstError.message}
            </span>
          ) : (
            <span style={{ color: C.lineNumber }}>{result ? 'No errors.' : ' '}</span>
          )}
          <span className="ms-auto flex shrink-0 gap-3">
            <span style={{ color: C.error }}>✕ {result?.errors.length ?? 0}</span>
            <span style={{ color: C.warning }}>⚠ {(result?.warnings.length ?? 0) + (result?.lint.length ?? 0)}</span>
          </span>
        </div>
        {/* The bottom panel, with a tab for each kind of finding. */}
        <div className={`${compact ? 'h-28' : 'h-44'} overflow-auto border-t py-1 font-sans text-[13px]`} style={{ borderColor: C.border }}>
          {panel}
        </div>
        <div className="flex flex-wrap gap-1 border-t px-2 py-1 font-sans text-xs" style={{ borderColor: C.border, background: C.panel }}>
          {tabs.map((t) => (
            <button
              key={t.id}
              type="button"
              onClick={() => setTab(t.id)}
              className="rounded px-2 py-0.5"
              style={shown === t.id ? { background: C.border, color: C.text } : { color: C.lineNumber }}
            >
              {t.label}
              {t.count ? ` (${t.count})` : ''}
            </button>
          ))}
        </div>
      </div>
      <div className="mt-2 flex flex-wrap items-center gap-3 text-sm">
        <label>
          Godot{' '}
          <select
            value={godot}
            onChange={(e) => setGodot(e.target.value as GodotVersion)}
            className="rounded border bg-fd-card px-1"
          >
            <option value="4.8">4.8</option>
            <option value="4.7">4.7</option>
            <option value="4.6">4.6</option>
          </select>
        </label>
        <label>
          Warnings{' '}
          <select value={preset} onChange={(e) => setPreset(e.target.value)} className="rounded border bg-fd-card px-1">
            <option value="defaults">Godot&apos;s defaults</option>
            <option value="all">Every warning on</option>
            {preset === 'custom' && <option value="custom">Custom</option>}
          </select>
        </label>
        {compact ? (
          <>
            {answer !== undefined && source !== answer && (
              <button type="button" onClick={() => setSource(answer)} className="cursor-pointer underline">
                Show the solution
              </button>
            )}
            {initial?.source !== undefined && source !== initial.source && (
              <button type="button" onClick={() => setSource(initial.source ?? '')} className="cursor-pointer underline">
                Start over
              </button>
            )}
            <a href={playgroundUrl({ source, godot, levels, settings })} className="underline">
              Open in Playground
            </a>
          </>
        ) : (
          <button type="button" onClick={share} className="rounded border px-2 py-0.5">
            {copied ? 'Link copied' : 'Share link'}
          </button>
        )}
      </div>
      {!compact && (
        <details className="mt-2 text-sm" open={settings !== '' || undefined}>
          <summary className="cursor-pointer">Lint and format settings (as in gdsuite.toml)</summary>
          <textarea
            aria-label="gdsuite.toml"
            spellCheck={false}
            rows={5}
            value={settings}
            onChange={(event) => setSettings(event.target.value)}
            placeholder={'[lint]\nenable = ["comment-space"]'}
            className="mt-2 block w-full rounded border bg-fd-card p-2 font-mono text-xs"
          />
        </details>
      )}
      {!compact && defaults.length > 0 && (
        <details className="mt-2 text-sm">
          <summary className="cursor-pointer">Each warning&apos;s level (as in Project Settings → Debug → GDScript)</summary>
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
  );
}
