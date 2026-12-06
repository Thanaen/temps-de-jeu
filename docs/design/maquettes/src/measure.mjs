// Mesure dans Chrome la hauteur réelle du contenu de chaque planche, à sa largeur, et l'écrit dans out/heights.json.
// build.mjs relit ce fichier : planches fixes ajustées au contenu, écrans jamais plus courts que leur contenu.
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
const OUT = path.resolve(import.meta.dirname, '../out');
const boards = JSON.parse(fs.readFileSync(`${OUT}/boards.json`, 'utf8'));
const res = {};
for (const b of boards) {
  const dom = execFileSync('google-chrome', ['--headless=new', '--no-sandbox', '--disable-gpu', '--hide-scrollbars', `--window-size=${b.w},200`, '--virtual-time-budget=1500', '--dump-dom', `file://${OUT}/preview/${b.file}.html`], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'], maxBuffer: 64e6 });
  const m = dom.match(/data-content-h="(\d+)"/);
  if (m) res[b.file] = Number(m[1]); else console.log(`pas de mesure pour ${b.file}`);
}
fs.writeFileSync(`${OUT}/heights.json`, JSON.stringify(res, null, 1));
console.log(Object.entries(res).map(([k, v]) => `${k} ${v}`).join('\n'));
