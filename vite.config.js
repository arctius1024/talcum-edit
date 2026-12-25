import { defineConfig } from "vite";
import { sveltekit } from "@sveltejs/kit/vite";
import { vitePreprocess } from "@sveltejs/vite-plugin-svelte";
// Tauri doesn't have a Node.js server to do proper SSR
// so we use adapter-static with a fallback to index.html to put the site in SPA mode
// See: https://svelte.dev/docs/kit/single-page-apps
// See: https://v2.tauri.app/start/frontend/sveltekit/ for more info
import adapter from "@sveltejs/adapter-static";
// @ts-expect-error type error without @types/node package
import process from "node:process";
const host = process.env.TAURI_DEV_HOST;

/**
 * Compiles a component before serving its styles. WebKit re-requests everything
 * the last page load used at once, so after a dev server restart styles can be
 * asked for before their component; vite-plugin-svelte then serves (and Vite
 * caches) the component's source as CSS, which breaks the layout.
 * @returns {import("vite").Plugin}
 */
function compileBeforeStyles() {
  return {
    name: "talcum:compile-before-styles",
    apply: "serve",
    configureServer(server) {
      server.middlewares.use(async (req, _res, next) => {
        // @ts-expect-error type error without @types/node package
        const [path, query = ""] = (req.url ?? "").split("?");
        if (path.endsWith(".svelte") && /(^|&)type=style(&|$)/.test(query)) {
          // A compile error is reported by the request for the component itself.
          await server.environments.client.transformRequest(path).catch(() => {});
        }
        next();
      });
    },
  };
}

// https://vite.dev/config/
export default defineConfig(() => ({
  plugins: [
    compileBeforeStyles(),
    sveltekit({
      preprocess: vitePreprocess(),
      adapter: adapter({
        fallback: "index.html",
      }),
    }),
  ],

  // Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
  //
  // 1. prevent Vite from obscuring rust errors
  clearScreen: false,
  // 2. tauri expects a fixed port, fail if that port is not available
  server: {
    port: 1420,
    strictPort: true,
    host: host || "127.0.0.1",
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      // 3. tell Vite to ignore watching `src-tauri`
      ignored: ["**/src-tauri/**"],
    },
  },
}));
