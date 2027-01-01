import assert from 'node:assert/strict';
import test from 'node:test';
import { channelName, pickReleases } from '../lib/docs/releases.ts';

const release = (tag_name, day, draft = false) => ({
  tag_name,
  published_at: `2027-01-${String(day).padStart(2, '0')}T00:00:00Z`,
  draft,
  html_url: '',
  assets: [],
});
const tags = (releases, product) => {
  const { latest, nightly } = pickReleases(releases, product);
  return [latest?.tag_name, nightly?.tag_name];
};

test('each product has its own releases', () => {
  const releases = [
    release('workbench-v0.1.0-nightly.20270105.1.1', 5),
    release('v0.2.1-nightly.20270104.9.1', 4),
    release('workbench-v0.1.0-alpha.1', 3),
    release('engine-v0.1.0-alpha.1', 6),
    release('v0.2.0', 2),
    release('workbench-demos', 6),
    release('nightly', 6),
    release('v9.0.0', 7, true),
  ];
  assert.deepEqual(tags(releases, 'gdsuite'), ['v0.2.0', 'v0.2.1-nightly.20270104.9.1']);
  assert.deepEqual(tags(releases, 'engine'), ['engine-v0.1.0-alpha.1', undefined]);
  assert.deepEqual(tags(releases, 'workbench'), [
    'workbench-v0.1.0-alpha.1',
    'workbench-v0.1.0-nightly.20270105.1.1',
  ]);
});

test('a nightly older than the latest release is left out', () => {
  const nightly = release('v0.2.1-nightly.20270104.9.1', 4);
  assert.deepEqual(tags([nightly, release('v0.2.1', 5)], 'gdsuite'), ['v0.2.1', undefined]);
  // Even when its build ended after the release.
  assert.deepEqual(tags([nightly, release('v0.2.1', 3)], 'gdsuite'), ['v0.2.1', undefined]);
  assert.deepEqual(tags([nightly, release('v0.3.0', 3)], 'gdsuite'), ['v0.3.0', undefined]);
  const workbench = release('workbench-v0.1.0-nightly.20270104.1.1', 4);
  assert.deepEqual(tags([workbench, release('workbench-v0.1.0-alpha.2', 5)], 'workbench'), [
    'workbench-v0.1.0-alpha.2',
    undefined,
  ]);
});

test('a stable release comes before a newer preview', () => {
  assert.deepEqual(tags([release('v1.0.0-rc.1', 5), release('v0.9.0', 2)], 'gdsuite'), ['v0.9.0', undefined]);
  assert.deepEqual(tags([], 'gdsuite'), [undefined, undefined]);
});

test('the name of a channel', () => {
  assert.equal(channelName('v1.0.0'), 'Stable');
  assert.equal(channelName('workbench-v0.1.0-alpha.1'), 'Alpha');
  assert.equal(channelName('v1.0.0-rc.1'), 'RC');
});
