import { fileURLToPath } from "node:url";
import { generatePublicConfig } from "@inflatable-cookie/underlay/config";

// The config stack lives at the repository root, the output in this app.
await generatePublicConfig({
  projectRoot: fileURLToPath(new URL("../../..", import.meta.url)),
  output: fileURLToPath(new URL("../src/lib/config/public-api.generated.ts", import.meta.url)),
});
