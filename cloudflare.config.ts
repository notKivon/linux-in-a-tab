import { defineConfig } from "cf/config";

export default defineConfig({
  worker: {
    name: "linux-in-a-tab",
    compatibilityDate: "2026-12-01",
    domains: ["linux.11123334.xyz"],
  },
});
