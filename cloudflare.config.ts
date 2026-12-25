import { bindings, defineConfig } from "cf/config";

export default defineConfig({
  worker: {
    name: "linux-in-a-tab",
    compatibilityDate: "2026-12-01",
    domains: ["linux.11123334.xyz"],
    // Serves /relay, which gives Linux a network. All else is files from web/.
    entrypoint: "./worker/relay.js",
    env: {
      // Unlocks sites other than Alpine's packages.
      PASSCODE: bindings.secret(),
      // New connections for each visitor.
      LIMIT: bindings.rateLimit({ namespace: "1", simple: { limit: 300, period: 60 } }),
    },
  },
});
