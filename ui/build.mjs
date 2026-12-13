// Builds the top bar of Bloxkeep's browser windows (RobloxManager/wwwroot/browser.html, a WebView2 page: the rest of the
// window is roblox.com) from ui/src/pages/browser.tsx: wwwroot/ui-browser.js, starting with the words its code can ask
// for (window.I18N, from the app's ui-gpui/assets/words.json), and wwwroot/ui-browser.css (src/browser/browser.css).
// Generated files: not committed; scripts/build.bat runs this before every build.
//   node build.mjs          once
//   node build.mjs --watch  again on every change (with dev/browser-preview.html open)
import * as esbuild from 'esbuild';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const WWW = path.join(HERE, '..', 'RobloxManager', 'wwwroot');
const WORDS = path.join(HERE, '..', 'ui-gpui', 'assets', 'words.json');
const CSS = path.join(HERE, 'src', 'browser', 'browser.css');
const BANNER = '/* Bloxkeep: built from ui/src by ui/build.mjs. Edit the source, not this file. */';

/**
 * The words a bundle's code can ask for: each key written in it, each key a `prefix.${…}` or "prefix." + … in it can
 * make, and each one's singular ("…1") and plural twin (tn picks the "1" key; Vietnamese falls back from it to the plural).
 */
function wordsFor(code, dict) {
  const keys = new Set(Object.values(dict).flatMap(Object.keys));
  const prefixes = new Set([...code.matchAll(/([A-Za-z][\w.-]*\.)(?:\$\{|["'`]\s*\+)/g)].map(m => m[1]));
  const used = new Set([...keys].filter(k => code.includes(k) || [...prefixes].some(p => k.startsWith(p))));
  for (const k of [...used]) {
    if (keys.has(`${k}1`)) used.add(`${k}1`);
    if (k.endsWith('1') && keys.has(k.slice(0, -1))) used.add(k.slice(0, -1));
  }
  return Object.fromEntries(Object.entries(dict).map(([lang, all]) => [lang, Object.fromEntries(Object.entries(all).filter(([k]) => used.has(k)))]));
}

/** Writes what esbuild built with its words in front, and the stylesheet beside it. */
const write = {
  name: 'bloxkeep-write',
  setup(build) {
    build.onEnd(result => {
      if (result.errors.length) return;
      const dict = JSON.parse(fs.readFileSync(WORDS, 'utf8'));
      for (const out of result.outputFiles) {
        const words = `window.I18N=${JSON.stringify(wordsFor(out.text, dict))};`;
        const text = out.text.startsWith(BANNER) ? `${BANNER}\n${words}${out.text.slice(BANNER.length)}` : words + out.text;
        fs.writeFileSync(out.path, text);
      }
      fs.copyFileSync(CSS, path.join(WWW, 'ui-browser.css'));
    });
  },
};

const options = {
  entryPoints: { 'ui-browser': path.join(HERE, 'src', 'pages', 'browser.tsx') },
  outdir: WWW,
  write: false, // the plugin above writes it
  plugins: [write],
  bundle: true,
  format: 'iife', // one classic script
  target: 'chrome120', // WebView2 is Edge's engine, kept up to date by Windows
  jsx: 'automatic',
  minify: true,
  define: { 'process.env.NODE_ENV': '"production"' },
  legalComments: 'eof', // React's MIT notice stays with its code
  banner: { js: BANNER },
  logLevel: 'warning',
};

if (process.argv.includes('--watch')) {
  const ctx = await esbuild.context(options);
  await ctx.watch();
  // The words and the stylesheet aren't modules of the bundle: a change to them builds again too.
  let soon = null;
  for (const f of [WORDS, CSS]) fs.watch(f, () => { clearTimeout(soon); soon = setTimeout(() => ctx.rebuild(), 100); });
  console.log('Watching ui/src, words.json and browser.css…');
} else {
  await esbuild.build(options);
}
