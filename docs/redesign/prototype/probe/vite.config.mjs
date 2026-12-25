// 在 apps/desktop 里运行：pnpm exec vite build --config ../../docs/redesign/prototype/probe/vite.config.mjs
import { createRequire } from "node:module";
const app = createRequire(`${process.cwd()}/package.json`), solid = `${process.cwd()}/node_modules/solid-js`;
const { default: plugin } = await import(app.resolve("vite-plugin-solid"));
export default {
  root: import.meta.dirname,
  plugins: [plugin()],
  resolve: { alias: [
    { find: "solid-js/web", replacement: `${solid}/web/dist/web.js` },
    { find: "solid-js/store", replacement: `${solid}/store/dist/store.js` },
    { find: /^solid-js$/, replacement: `${solid}/dist/solid.js` },
  ] },
  build: { target: "safari16", outDir: process.env.OUT, emptyOutDir: true, lib: { entry: "main.tsx", formats: ["iife"], name: "probe", fileName: () => "probe.js" } },
};
