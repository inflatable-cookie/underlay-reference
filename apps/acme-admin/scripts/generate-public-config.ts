import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

// Interim: the pinned Underlay root package does not export `loadConfig` or
// `generatePublicConfig`, so this reads `[app.urls]` through the legacy loader.
// It applies no env bindings or deployed checks.
import {
  loadConfigStack,
  readDottedValue,
  type ConfigTable,
} from "@inflatable-cookie/underlay/server/config-stack";

const appRoot = fileURLToPath(new URL("..", import.meta.url));
const configRoot = fileURLToPath(new URL("../../..", import.meta.url));
const outputPath = join(appRoot, "src/lib/config/public-api.generated.ts");

export function generatePublicApiConfig(): void {
  const config = loadConfigStack({ projectRoot: configRoot });
  const publicApiConfig = {
    baseUrl: requiredString(config, "app.urls.api_base_url"),
    apiVersion: requiredString(config, "app.urls.api_version"),
    frontUrl: requiredString(config, "app.urls.front_url"),
    adminUrl: requiredString(config, "app.urls.admin_url"),
  };

  mkdirSync(dirname(outputPath), { recursive: true });
  writeFileSync(
    outputPath,
    `export const publicApiConfig = ${JSON.stringify(publicApiConfig, null, 2)} as const;\n`,
  );
}

function requiredString(config: ConfigTable, key: string): string {
  const value = readDottedValue(config, key);
  if (typeof value !== "string" || value.trim().length === 0) {
    throw new Error(`Missing string config value: ${key}`);
  }
  return value;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  generatePublicApiConfig();
}
