// Writes public/version.json, which Rustify reads to update itself.
// Usage: node release.mjs "What's new" "Another line"   (after copying the builds to public/)
import { createHash } from 'node:crypto'
import { readFileSync, writeFileSync } from 'node:fs'

const version = readFileSync('src/brand.ts', 'utf8').match(/VERSION = '([^']+)'/)[1]
const cargo = readFileSync('../Cargo.toml', 'utf8').match(/^version = "([^"]+)"/m)[1]
if (version !== cargo) throw new Error(`brand.ts says ${version}, Cargo.toml says ${cargo}`)
const notes = process.argv.slice(2)
if (!notes.length) throw new Error('Give at least one line about what is new')

const files = Object.fromEntries(
  Object.entries({ windows: 'Rustify.exe', linux: 'Rustify-linux-x86_64.tar.gz', android: 'Rustify.apk' }).map(([os, file]) => {
    const bytes = readFileSync(`public/${file}`)
    return [os, { file, sha256: createHash('sha256').update(bytes).digest('hex'), size: bytes.length }]
  }),
)
writeFileSync('public/version.json', JSON.stringify({ version, notes, files }, null, 2) + '\n')
console.log(`version.json: ${version}`)
