import solid from "@solidjs/vite-plugin";
import { defineConfig } from "vite";

// `mise run web:dev` expects the API on 8080; BIZKIT_API points the proxy elsewhere.
const api = process.env["BIZKIT_API"] ?? "http://127.0.0.1:8080";
const proxied = ["/api", "/mcp", "/auth", "/__test"];

export default defineConfig({
  plugins: [solid()],
  server: {
    proxy: Object.fromEntries(proxied.map((prefix) => [prefix, { target: api }])),
  },
  build: {
    target: "es2023",
    // Fonts stay files, never data URLs, so the cache and the CSP see them as assets.
    assetsInlineLimit: 0,
  },
});
