import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { logoKit } from '../site/src/lib/logo-kit.js';

const root = dirname(import.meta.dirname);
const { files, archive } = await logoKit(root);
for (const [file, contents] of Object.entries(files)) {
  const output = join(root, 'target', file);
  mkdirSync(dirname(output), { recursive: true });
  writeFileSync(output, contents);
}
writeFileSync(join(root, 'target/GladTerm-logo-kit.zip'), archive);
console.log(
  `Generated ${Object.keys(files).length} files in target/GladTerm-logo-kit/ and target/GladTerm-logo-kit.zip.`,
);
