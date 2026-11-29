declare module "$app/env" {
  export const browser: boolean;
  export const dev: boolean;
  export const building: boolean;
  export const version: string;
}

declare module "$app/state" {
  export const page: {
    url: URL;
    params: Record<string, string>;
    route: { id: string | null };
    status: number;
    error: unknown;
    data: Record<string, unknown>;
    form: unknown;
    state: Record<string, unknown>;
  };
}
