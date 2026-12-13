import assert from 'node:assert/strict';
import fs from 'node:fs';

const read = file => fs.readFileSync(file, 'utf8');
const html = read('out/reference/diagnostics.html');
const examples = JSON.parse(read('content/lint-examples.json'));
const reference = 'lib/generated/godot-reference.json';
if (fs.existsSync(reference)) {
  for (const { code, example } of JSON.parse(read(reference)).warnings) {
    // EMPTY_FILE has a valid zero-length example.
    if (example !== null) examples[code.toLowerCase().replaceAll('_', '-')] = [example];
  }
}

const cards = new Map([...html.matchAll(/<article id="([^"]+)"[^>]*>(.*?)<\/article>/gs)]
  .map(([, id, body]) => [id, body]));
for (const [id, sources] of Object.entries(examples)) {
  const card = cards.get(id);
  assert.ok(card, 'Missing catalog entry: ' + id);
  const links = [...card.matchAll(/href="[^"]*\/playground#([^"]+)"/g)];
  const states = links.map(([, hash]) => JSON.parse(Buffer.from(hash, 'base64url').toString()));
  assert.deepEqual(states.map(state => state.s), sources, 'Wrong Playground source: ' + id);
  if (sources.length === 1) {
    assert.equal(states[0].l[id.toUpperCase().replaceAll('-', '_')], 1, 'Warning disabled: ' + id);
  }
}
console.log('Verified Playground links for ' + Object.keys(examples).length + ' diagnostics');
