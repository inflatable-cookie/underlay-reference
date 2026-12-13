import adapter from "@sveltejs/adapter-static";
/// <reference types="node" />

import { sveltekit } from "@sveltejs/kit/vite";
import { defineConfig } from "vitest/config";
import type { PluginOption } from "vite";
import { fileURLToPath } from "node:url";
import { publicApiConfig } from "./src/lib/config/public-api.generated";

const apiClientSrc = fileURLToPath(
  new URL("../../packages/acme-client/src", import.meta.url),
);

const declaredAllowedHosts = [
  "acme.test",
  "admin.acme.test",
  "api.acme.test",
];

// Scoped worktree hostnames (e.g. acme-w<key>.test) arrive via the bundle's
// EFFIGY_PROFILE_ALLOWED_HOSTS contract as a comma-separated list.
function resolveAllowedHosts(): string[] {
  const extra = (process.env.EFFIGY_PROFILE_ALLOWED_HOSTS ?? "")
    .split(",")
    .map((host) => host.trim())
    .filter((host) => host.length > 0);
  return [...new Set([...declaredAllowedHosts, ...extra])];
}

export default defineConfig({
  plugins: [
    {
      name: "decode-encoded-fs-paths",
      enforce: "pre",
      configureServer(server) {
        server.middlewares.use((req, _res, next) => {
          const url = req.url;
          if (!url || !url.startsWith("/@fs/")) {
            next();
            return;
          }

          const [pathname, search] = url.split("?", 2);
          try {
            const decodedPathname = decodeURIComponent(pathname);
            if (decodedPathname !== pathname) {
              req.url = decodedPathname + (search ? `?${search}` : "");
            }
          } catch {
            // If decoding fails, fall back to original URL.
          }

          next();
        });
      },
    },
    sveltekit({
      adapter: adapter({ fallback: "200.html", strict: true }),
      alias: { "@app": "src", "@api-client": "../../packages/acme-client/src" },
      prerender: { handleUnseenRoutes: "ignore" },
      // Kit writes the policy as a meta tag with hashes for the prerendered
      // inline bootstrap. frame-ancestors is header-only, so static/_headers
      // keeps it.
      csp: {
        mode: "auto",
        directives: {
          "default-src": ["self"],
          "script-src": ["self"],
          "style-src": ["self", "unsafe-inline"],
          "img-src": ["self", "data:", "https:"],
          "font-src": ["self"],
          "connect-src": ["self", publicApiConfig.baseUrl],
          "frame-src": ["self"],
          "media-src": ["self"],
          "object-src": ["none"],
          "form-action": ["self"],
          "base-uri": ["self"],
        },
      },
    }) as PluginOption,
  ],
  build: {
    chunkSizeWarningLimit: 1200,
  },
  resolve: {
    alias: {
      "@api-client": apiClientSrc,
    },
    dedupe: ["@inflatable-cookie/underlay"],
  },
  optimizeDeps: {
    exclude: [
      "@inflatable-cookie/underlay",
      "@inflatable-cookie/underlay/nightfire",
      "@inflatable-cookie/nightfire",
      "@inflatable-cookie/underlay/runtime",
      "@inflatable-cookie/underlay/styles",
      "@inflatable-cookie/underlay/client",
    ],
  },
  ssr: {
    noExternal: ["bits-ui", "svelte-toolbelt", "lucide-svelte"],
  },
  server: {
    port: 41003,
    allowedHosts: resolveAllowedHosts(),
    watch: {
      // Always use polling: this codebase runs exclusively inside Docker containers
      // where inotify/fs.events don't propagate from the host filesystem.
      usePolling: true,
      ignored: [
        "!**/node_modules/@inflatable-cookie/underlay/**",
        "!**/node_modules/@acme/api-client/**",
      ],
    },
  },
  test: {
    include: ["src/**/*.{test,spec}.ts"],
    environment: "node",
  },
});
