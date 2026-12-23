// Packs the pets' drawings into ui-gpui/assets/pet/pets.bin, the pack the app reads them from (src/pet.rs): each folder
// with a pet.json (one kind: its pet.json and strips) and things/ (what they share), all PNG.
// node scripts/pack-pet.mjs <drawings folder>
import fs from 'node:fs';
import path from 'node:path';

const [from] = process.argv.slice(2);
if (!from) {
  console.error('node scripts/pack-pet.mjs <drawings folder>');
  process.exit(1);
}
const long = n => { const b = Buffer.alloc(4); b.writeUInt32LE(n); return b; };
const folders = fs.readdirSync(from).filter(d => d === 'things' || fs.existsSync(path.join(from, d, 'pet.json'))).sort();
const names = folders.flatMap(d => fs.readdirSync(path.join(from, d)).filter(f => f === 'pet.json' || f.endsWith('.png')).sort().map(f => `${d}/${f}`));
const body = Buffer.concat([Buffer.from('BKFX'), long(names.length), ...names.flatMap(n => {
  const name = Buffer.from(n), file = fs.readFileSync(path.join(from, n));
  return [long(name.length), name, long(file.length), file];
})]);
const to = path.join(import.meta.dirname, '..', 'ui-gpui', 'assets', 'pet');
fs.mkdirSync(to, { recursive: true });
fs.writeFileSync(path.join(to, 'pets.bin'), body);
console.log(`${folders.join(', ')}: ${names.length} files, ${(body.length / 1024).toFixed(0)} KB`);
