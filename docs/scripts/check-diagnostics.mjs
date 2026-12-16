import assert from 'node:assert/strict';
import fs from 'node:fs';

const read = file => fs.readFileSync(file, 'utf8');
const reference = 'lib/generated/godot-reference.json';
if (!fs.existsSync(reference)) {
  console.log('No examples to check: scripts/build-playground.sh was not run');
  process.exit();
}
const { lint, warnings } = JSON.parse(read(reference)).examples;
const slug = code => code.toLowerCase().replaceAll('_', '-');

/** The states of the Playground links in a part of a page. */
const states = part => [...part.matchAll(/href="[^"]*\/playground#([^"]+)"/g)]
  .map(([, hash]) => JSON.parse(Buffer.from(hash, 'base64url').toString()));

const cards = new Map([...read('out/reference/diagnostics.html')
  .matchAll(/<article id="([^"]+)"[^>]*>(.*?)<\/article>/gs)].map(([, id, body]) => [id, body]));
const rules = read('out/reference/lint-rules.html').split(/<h2[^>]* id="/);
const all = [...Object.entries(lint), ...Object.entries(warnings)];
for (const [code, { before, settings }] of all) {
  const id = slug(code);
  const expected = { s: before, g: '4.8', l: code in warnings ? { [code]: 1 } : {} };
  if (settings) expected.t = settings;
  assert.ok(cards.has(id), 'Missing catalog entry: ' + id);
  assert.deepEqual(states(cards.get(id)), [expected], 'Wrong Playground link: ' + id);
  if (code in lint) {
    const section = rules.find(part => part.startsWith(id + '"'));
    assert.ok(section, 'Missing lint rule: ' + id);
    assert.deepEqual(states(section), [expected], 'Wrong example under the rule: ' + id);
  }
}
console.log('Verified Playground links for ' + all.length + ' diagnostics');
