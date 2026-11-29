import { defineEnvVars } from "@sveltejs/kit/env";

export const variables = defineEnvVars({ CSP_REPORT_ONLY: { schema: (value) => value } });
