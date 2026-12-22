# rustify.website

The Rustify landing page: Vite + React 19 + TypeScript, Tailwind CSS v4, framer-motion.

```bash
npm install
npm run dev        # http://localhost:5173
```

## Deploying

1. Copy the release builds next to the page, so the Download buttons work:
   `cp ../target/x86_64-pc-windows-gnu/release/rustify.exe public/Rustify.exe`
   `cp ../target/release/apk/Rustify.apk public/Rustify.apk`
   and the packed Linux build as `public/Rustify-linux-x86_64.tar.gz`.
2. Set the version in `src/brand.ts`, then `node release.mjs "What's new" …`. It writes `public/version.json`,
   which is how installed copies of Rustify find out about the update and check the download.
3. `npm run build`. The `dist/` folder is the whole site; host it anywhere static
   (Cloudflare Pages / Workers, Netlify, GitHub Pages).

Version, file size, the download link and the performance numbers live in `src/brand.ts`.

The live site is the Cloudflare Pages project `getrustify` → https://getrustify.pages.dev.
With a Cloudflare API token: `npx wrangler pages deploy dist --project-name getrustify --branch main`.
