import adapter from "@sveltejs/adapter-static";
/// <reference types="node" />

import { sveltekit } from "@sveltejs/kit/vite";
import { defineConfig } from "vitest/config";
import type { PluginOption } from "vite";
import { realpathSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { publicApiConfig as testPublicApiConfig } from "./src/lib/config/public-api.generated-stub.ts";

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

// Tests use the committed stub instead of the generated module: no
// selected environment, vault secret, or prior `config:generate` run is needed, a test
// run never writes the generated file dev and build load, and parallel test
// suites cannot clash over rewritten values. The gate is Vitest's env, its
// `test` mode, and the `serve` command, so a leaked VITEST cannot stub a
// build. Dev and build still load the generated file, so they keep requiring
// the selected environment through `config:generate`.
const testPublicApiConfigPath = fileURLToPath(
  new URL("./src/lib/config/public-api.generated-stub.ts", import.meta.url),
);
const generatedPublicApiConfigUrl = new URL(
  "./src/lib/config/public-api.generated.ts",
  import.meta.url,
).href;

async function loadPublicApiConfig(isTestRun: boolean) {
  if (isTestRun) return testPublicApiConfig;
  // A variable specifier keeps the config bundler from resolving (and
  // failing on) this import before the test-mode branch above can skip it.
  const generated = (await import(
    /* @vite-ignore */
    generatedPublicApiConfigUrl
  )) as typeof import("./src/lib/config/public-api.generated");
  return generated.publicApiConfig;
}

// Vite's resolve.alias skips relative specifiers, and the generated module
// is imported relatively from public-api.ts, so tests redirect it with a
// resolveId plugin instead.
function testPublicApiConfigPlugin(): PluginOption {
  return {
    name: "test-public-api-config",
    enforce: "pre",
    resolveId(id) {
      if (/public-api\.generated(?:\.js|\.ts)?$/.test(id.split("?", 1)[0])) {
        return testPublicApiConfigPath;
      }
      return null;
    },
  };
}

function singlePoodleSvelteBuildCheck(): PluginOption {
  const seenDirs = new Set<string>();
  const resolvedRoots = new Set<string>();
  const marker = "/@inflatable-cookie/poodle-svelte/";
  return {
    name: "single-poodle-svelte-build-check",
    apply: "build",
    load(id) {
      const cleanId = id.split("?", 1)[0];
      const idx = cleanId.indexOf(marker);
      if (idx === -1) return null;
      const pkgDir = cleanId.slice(0, idx + marker.length - 1);
      if (seenDirs.has(pkgDir)) return null;
      seenDirs.add(pkgDir);
      try {
        resolvedRoots.add(realpathSync(pkgDir));
      } catch {
        resolvedRoots.add(pkgDir);
      }
      return null;
    },
    buildEnd() {
      if (resolvedRoots.size > 1) {
        throw new Error(
          `Build resolved ${resolvedRoots.size} copies of @inflatable-cookie/poodle-svelte:\n${[...resolvedRoots].join("\n")}`,
        );
      }
    },
  };
}

export default defineConfig(async ({ command, mode }) => {
  const isTestRun =
    process.env.VITEST === "true" && mode === "test" && command === "serve";
  const publicApiConfig = await loadPublicApiConfig(isTestRun);

  return {
    plugins: [
      ...(isTestRun ? [testPublicApiConfigPlugin()] : []),
      singlePoodleSvelteBuildCheck(),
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
      } as PluginOption,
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
      include: ["src/**/*.{test,spec}.ts", "tests/**/*.{test,spec}.ts"],
      environment: "node",
    },
  };
});
