// Which release the download page offers. GDSuite and Workbench publish in the same
// repository: `v1.2.3` and `workbench-v1.2.3`, with `-nightly.<date>.<run>.<attempt>`
// for their nightlies.
export type Product = 'gdsuite' | 'workbench';

export type Release = {
  tag_name: string;
  html_url: string;
  published_at: string;
  draft: boolean;
  assets: { name: string; browser_download_url: string }[];
};

export type Choice = {
  /** The latest stable release, or the latest preview while there is no stable one. */
  latest?: Release;
  /** The latest nightly, when it is newer than `latest`. */
  nightly?: Release;
};

const TAG = /^(workbench-)?v(\d+)\.(\d+)\.(\d+)(?:-([a-z]+)[0-9A-Za-z.-]*)?$/;

function parse(tag: string) {
  const match = TAG.exec(tag);
  if (!match) return null;
  return {
    product: (match[1] ? 'workbench' : 'gdsuite') as Product,
    core: [Number(match[2]), Number(match[3]), Number(match[4])],
    /** `nightly`, `alpha`, `beta`, `rc`, or nothing for a stable release. */
    pre: match[5] ?? '',
  };
}

/** What kind of release a tag is: Stable, Alpha, Beta or RC. */
export function channelName(tag: string) {
  const pre = parse(tag)?.pre ?? '';
  if (!pre) return 'Stable';
  return pre === 'rc' ? 'RC' : pre[0].toUpperCase() + pre.slice(1);
}

function isNewer(nightly: Release, latest: Release) {
  const [a, b] = [parse(nightly.tag_name)!, parse(latest.tag_name)!];
  const at = a.core.findIndex((part, i) => part !== b.core[i]);
  if (at >= 0) return a.core[at] > b.core[at];
  // 1.2.3-nightly came before 1.2.3. Next to a preview of 1.2.3, the date tells.
  return b.pre !== '' && Date.parse(nightly.published_at) > Date.parse(latest.published_at);
}

export function pickReleases(releases: Release[], product: Product): Choice {
  const own = releases
    .filter((release) => !release.draft && parse(release.tag_name)?.product === product)
    .sort((a, b) => Date.parse(b.published_at) - Date.parse(a.published_at));
  const pre = (release: Release) => parse(release.tag_name)!.pre;
  const latest =
    own.find((release) => pre(release) === '') ?? own.find((release) => pre(release) !== 'nightly');
  const nightly = own.find((release) => pre(release) === 'nightly');
  return { latest, nightly: nightly && (!latest || isNewer(nightly, latest)) ? nightly : undefined };
}
