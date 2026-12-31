import { mkdir, readFile, writeFile, copyFile } from 'node:fs/promises';
import { stripTypeScriptTypes } from 'node:module';
import { fileURLToPath } from 'node:url';
import path from 'node:path';

const root = fileURLToPath(new URL('../', import.meta.url));
const output = path.join(root, 'dist');
await mkdir(output, { recursive: true });
for (const name of ['index.html', 'styles.css', 'bridge-icon.png']) {
  await copyFile(path.join(root, 'src', name), path.join(output, name));
}
for (const name of ['main', 'locale']) {
  const source = await readFile(path.join(root, 'src', name + '.ts'), 'utf8');
  await writeFile(path.join(output, name + '.js'), stripTypeScriptTypes(source, {mode: 'strip'}));
}
console.log('UI built: local HTML, CSS, and TypeScript stripped to JS; no runtime npm dependencies.');
