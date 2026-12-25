import { defineWranglerConfig } from "wrangler/experimental-config";

// How cf builds the Worker. The rest is in cloudflare.config.ts.
export default defineWranglerConfig({
  assetsDirectory: "./web",
  types: { generate: false },
});
