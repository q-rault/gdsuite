import { test } from 'node:test';
import assert from 'node:assert/strict';
import { filterDiagnostics } from '../lib/docs/diagnostics.ts';

const items = [
  { id: 'unused-variable', group: 'Godot', setting: 'debug/gdscript/warnings/unused_variable' },
  { id: 'no-else-return', group: 'Lint', summary: 'An else follows a return', fixable: true },
  { id: 'nesting', group: 'Health', alias: 'nesting_threshold' },
];

test('accepts a pasted diagnostic, a setting, a report alias and words in any order', () => {
  for (const [query, index] of [
    ['coin.gd:2:1: warning[unused-variable]: unused coin', 0],
    ['UNUSED_VARIABLE', 0], ['gdscript/warnings', 0], ['nesting_threshold', 2], ['return follows', 1],
  ]) {
    assert.deepEqual(filterDiagnostics(items, query, 'All', false).visible, [items[index]]);
  }
});

test('group counts follow search and auto-fix even if the selected group is empty', () => {
  assert.deepEqual(filterDiagnostics(items, '', 'Health', true), { matches: [items[1]], visible: [] });
  assert.deepEqual(filterDiagnostics(items, '', 'Lint', true).visible, [items[1]]);
  assert.deepEqual(filterDiagnostics(items, 'missing', 'All', false).visible, []);
  assert.deepEqual(filterDiagnostics(items, '  ', 'All', false).visible, items);
});
