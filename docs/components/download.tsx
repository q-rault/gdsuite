'use client';

import Link from 'next/link';
import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from 'react';
import { PlatformIcon, type PlatformIconName } from '@/components/platform-icons';
import { channelName, pickReleases, type Choice, type Product, type Release } from '@/lib/docs/releases';

const REPO = 'https://github.com/q-rault/gdsuite';
const RELEASES = `${REPO}/releases`;
const API = 'https://api.github.com/repos/q-rault/gdsuite/releases?per_page=100';
const BASE_PATH = process.env.NEXT_PUBLIC_BASE_PATH ?? '';
const NAMES = { gdsuite: 'GDSuite', workbench: 'Workbench', engine: 'GDSuite Engine' };
// GitHub allows 60 requests an hour without an account.
const CACHE_MS = 10 * 60 * 1000;

// The docs are built at each release, and nightlies come between two: the page asks
// GitHub. Until it answers, or if it doesn't, each link goes to the releases page.
async function fetchChoice(product: Product): Promise<Choice> {
  const key = `gdsuite-download-${product}`;
  try {
    const cached = JSON.parse(sessionStorage.getItem(key) ?? 'null');
    if (cached && Date.now() - cached.at < CACHE_MS) return cached.choice;
  } catch {
    // No storage, or something else under this name: ask GitHub.
  }
  const releases: Release[] = [];
  let choice: Choice = {};
  // The latest release can be behind many nightlies.
  for (let page = 1; page <= 3 && !choice.latest; page += 1) {
    const response = await fetch(`${API}&page=${page}`);
    if (!response.ok) throw new Error(`GitHub answered ${response.status}`);
    const found: Release[] = await response.json();
    releases.push(...found);
    choice = pickReleases(releases, product);
    if (found.length < 100) break;
  }
  const trim = (release?: Release) =>
    release && {
      tag_name: release.tag_name,
      html_url: release.html_url,
      published_at: release.published_at,
      draft: false,
      assets: release.assets.map(({ name, browser_download_url }) => ({ name, browser_download_url })),
    };
  choice = { latest: trim(choice.latest), nightly: trim(choice.nightly) };
  try {
    sessionStorage.setItem(key, JSON.stringify({ at: Date.now(), choice }));
  } catch {
    // Not remembered: the next visit asks again.
  }
  return choice;
}

function age(date: string) {
  const format = new Intl.RelativeTimeFormat('en');
  const minutes = Math.max(1, Math.round((Date.now() - Date.parse(date)) / 60_000));
  if (minutes < 60) return format.format(-minutes, 'minute');
  const hours = Math.round(minutes / 60);
  return hours < 48 ? format.format(-hours, 'hour') : format.format(-Math.round(hours / 24), 'day');
}

type Channel = 'latest' | 'nightly';

export function Download({ product }: { product: Product }) {
  // Null while GitHub has not answered.
  const [choice, setChoice] = useState<Choice | null>(null);
  const [failed, setFailed] = useState(false);
  const [channel, setChannel] = useState<Channel>('latest');
  const tabs = useRef<Partial<Record<Channel, HTMLButtonElement | null>>>({});

  useEffect(() => {
    let current = true;
    fetchChoice(product).then(
      (found) => {
        if (!current) return;
        setChoice(found);
        const asked = new URLSearchParams(window.location.search).get('channel') === 'nightly';
        if (found.nightly && (asked || !found.latest)) setChannel('nightly');
      },
      () => current && setFailed(true),
    );
    return () => {
      current = false;
    };
  }, [product]);

  const release = choice?.[channel];
  const nightly = channel === 'nightly';
  const show = (next: Channel) => {
    setChannel(next);
    const url = new URL(window.location.href);
    if (next === 'nightly') url.searchParams.set('channel', 'nightly');
    else url.searchParams.delete('channel');
    window.history.replaceState(window.history.state, '', url);
  };
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return;
    event.preventDefault();
    const other = nightly ? 'latest' : 'nightly';
    show(other);
    tabs.current[other]?.focus();
  };
  const tab = (name: Channel, label: string) => (
    <button
      ref={(element) => {
        tabs.current[name] = element;
      }}
      type="button"
      role="tab"
      id={`download-${name}`}
      aria-controls="download-panel"
      aria-selected={channel === name}
      tabIndex={channel === name ? 0 : -1}
      onClick={() => show(name)}
      onKeyDown={onKeyDown}
    >
      {label}
    </button>
  );
  const hasTabs = Boolean(choice?.latest && choice.nightly);
  const version = release?.tag_name.replace(/^(workbench|engine)-/, '');
  const releases = product === 'engine' ? `${RELEASES}?q=engine-v&expanded=true` : RELEASES;

  return (
    <div className="download" data-nightly={nightly}>
      <header className="download-head">
        <div className="download-sky" aria-hidden="true" />
        <div className="download-title">
          {/* eslint-disable-next-line @next/next/no-img-element */}
          {product !== 'engine' && <img src={`${BASE_PATH}/${product}-icon.png`} alt="" width={64} height={64} />}
          <h1>Download {NAMES[product]}</h1>
        </div>
        {hasTabs && (
          <div className="download-toggle" role="tablist" aria-label="Release channel">
            <span className="download-thumb" aria-hidden="true" />
            {tab('latest', channelName(choice!.latest!.tag_name))}
            {tab('nightly', 'Nightly')}
          </div>
        )}
        <p className="download-version" aria-live="polite">
          {release ? (
            <a href={release.html_url} target="_blank" rel="noreferrer">
              {nightly ? `Nightly ${version!.split('-')[0]}, built ${age(release.published_at)}` : version}
              <span aria-hidden="true"> ↗</span>
              <span className="sr-only"> (release notes)</span>
            </a>
          ) : failed || choice ? (
            <a href={releases}>See the versions on GitHub</a>
          ) : (
            ' '
          )}
        </p>
      </header>
      <div
        id="download-panel"
        className="download-platforms"
        {...(hasTabs && { role: 'tabpanel', 'aria-labelledby': `download-${channel}` })}
      >
        {product === 'gdsuite' ? (
          <GDSuite release={release} nightly={nightly} />
        ) : product === 'workbench' ? (
          <Workbench release={release} />
        ) : <Engine release={release} loading={!choice && !failed} />}
      </div>
      <p className="download-all">
        All versions are on the{' '}
        <a href={releases} target="_blank" rel="noreferrer">
          GitHub releases page<span aria-hidden="true"> ↗</span>
        </a>
      </p>
    </div>
  );
}

function Section({ icon, name, children }: { icon: PlatformIconName; name: string; children: ReactNode }) {
  return (
    <section>
      <div className="download-platform">
        <PlatformIcon name={icon} />
        <h2>{name}</h2>
      </div>
      {children}
    </section>
  );
}

function Card({ href, name, format }: { href: string; name: string; format: string }) {
  return (
    <a className="download-card" href={href}>
      <span>{name}</span>
      <span>{format}</span>
    </a>
  );
}

function Command({ children }: { children: string }) {
  const [copied, setCopied] = useState(false);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => clearTimeout(timer.current), []);
  const copy = () =>
    navigator.clipboard.writeText(children).then(
      () => {
        setCopied(true);
        clearTimeout(timer.current);
        timer.current = setTimeout(() => setCopied(false), 2000);
      },
      () => undefined,
    );
  return (
    <div className="download-command">
      <code>{children}</code>
      <button type="button" onClick={copy} aria-label={`Copy: ${children}`}>
        {copied ? 'Copied' : 'Copy'}
      </button>
    </div>
  );
}

function GDSuite({ release, nightly }: { release?: Release; nightly: boolean }) {
  const find = (end: string) => release?.assets.find((asset) => asset.name.endsWith(end))?.browser_download_url;
  const link = (end: string) => find(end) ?? RELEASES;
  const scripts = `${RELEASES}/latest/download`;
  return (
    <>
      <Section icon="terminal" name="Terminal">
        <p>macOS and Linux</p>
        <Command>{`curl -fsSL ${scripts}/install.sh | ${nightly ? 'GDSUITE_VERSION=nightly ' : ''}sh`}</Command>
        <p>Windows, in PowerShell</p>
        <Command>{`${nightly ? '$env:GDSUITE_VERSION="nightly"; ' : ''}irm ${scripts}/install.ps1 | iex`}</Command>
        <p>
          Then <Link href="/install">set your project up</Link>.
          {nightly && (
            <>
              {' '}
              Nightlies are test builds: <Link href="/install#stable-and-nightly">how to go back to stable</Link>.
            </>
          )}
        </p>
      </Section>
      <Section icon="macos" name="macOS">
        <div className="download-cards">
          <Card href={link('-aarch64-apple-darwin.tar.gz')} name="Apple Silicon (arm64)" format=".tar.gz" />
        </div>
        <p>
          On an Intel Mac? <a href={link('-x86_64-apple-darwin.tar.gz')}>Download the x86_64 version</a>.
        </p>
        <p>
          The first time, macOS may say that it can&apos;t open GDSuite, because we haven&apos;t registered it with
          Apple. <Link href="/troubleshooting#common-problems">How to allow it</Link>.
        </p>
      </Section>
      <Section icon="windows" name="Windows">
        <div className="download-cards">
          <Card href={link('-x86_64-pc-windows-msvc.zip')} name="Windows 10, 11" format=".zip · x86_64" />
        </div>
      </Section>
      <Section icon="linux" name="Linux">
        <div className="download-cards">
          <Card href={link('-x86_64-unknown-linux-musl.tar.gz')} name="Linux x86_64" format=".tar.gz" />
          <Card href={link('-aarch64-unknown-linux-musl.tar.gz')} name="Linux arm64" format=".tar.gz" />
        </div>
      </Section>
      <Section icon="editor" name="Editors">
        <div className="download-cards">
          <Card
            href={release?.assets.find((asset) => asset.name.startsWith('gdsuite-addon-'))?.browser_download_url ?? RELEASES}
            name="Godot addon"
            format=".zip · Godot 4.6 or newer"
          />
          {/* Nightlies don't have it. */}
          {(!release || find('.vsix')) && <Card href={link('.vsix')} name="VS Code extension" format=".vsix" />}
        </div>
        <p>
          New to GDSuite? Open the <a href={link('gdsuite-example.zip')}>example project</a>, with the addon in it.
        </p>
      </Section>
    </>
  );
}

function Workbench({ release }: { release?: Release }) {
  const archive = (format: string) =>
    release ? `${REPO}/archive/refs/tags/${release.tag_name}.${format}` : RELEASES;
  // Made by apps/workbench/package.sh. Releases from before it only have the source.
  const app = release?.assets.find((asset) => asset.name === 'gdsuite-workbench-macos-arm64.zip');
  return (
    <>
      {app && (
        <Section icon="macos" name="macOS">
          <div className="download-cards">
            <Card href={app.browser_download_url} name="Apple Silicon (arm64)" format=".zip" />
          </div>
          <p>It needs macOS 13 or newer, and Godot 4.8 in your Applications folder.</p>
          <p>
            The first time, macOS will refuse to open the app, because we haven&apos;t registered it with Apple. To
            allow it, go to <strong>System Settings → Privacy &amp; Security</strong> and choose{' '}
            <strong>Open Anyway</strong>. You only do this once.
          </p>
        </Section>
      )}
      <Section icon="source" name="Source code">
        <div className="download-cards">
          <Card href={archive('zip')} name="Windows" format=".zip" />
          <Card href={archive('tar.gz')} name="macOS and Linux" format=".tar.gz" />
        </div>
        <p>
          {app
            ? 'Or build Workbench from its source code, on any system, with Rust and Godot 4.8.'
            : 'There is no ready-made app yet: you build Workbench from its source, with Rust and Godot 4.8.'}{' '}
          <Link href="/install">See how</Link>.
        </p>
      </Section>
      <Section icon="terminal" name="Terminal">
        <p>Or get it with Git</p>
        <Command>{`git clone --depth 1 ${release ? `--branch ${release.tag_name} ` : ''}${REPO}.git`}</Command>
      </Section>
    </>
  );
}

function Engine({ release, loading }: { release?: Release; loading: boolean }) {
  const platforms = [
    { icon: 'windows', name: 'Windows', suffix: 'windows-x86_64.zip', arch: 'x86_64', format: '.zip' },
    { icon: 'linux', name: 'Linux', suffix: 'linux-x86_64.tar.gz', arch: 'x86_64', format: '.tar.gz' },
    { icon: 'macos', name: 'macOS', suffix: 'macos-arm64.tar.gz', arch: 'Apple Silicon', format: '.tar.gz' },
  ] as const;
  const downloads = platforms.flatMap((platform) => {
    const asset = release?.assets.find(({ name }) => name === `gdsuite-engine-${platform.suffix}`);
    return asset ? [{ ...platform, href: asset.browser_download_url }] : [];
  });
  if (!downloads.length) {
    return <p>{loading ? 'Checking for Engine builds…' : 'No Engine builds are available here. See GitHub for release status.'}</p>;
  }
  return downloads.map(({ icon, name, href, arch, format }) => (
    <Section key={icon} icon={icon} name={name}>
      <Card href={href} name={arch} format={format} />
    </Section>
  ));
}
