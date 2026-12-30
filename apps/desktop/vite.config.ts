import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import path from "node:path";

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
  resolve: {
    alias: {
      "@shared-models": path.resolve(__dirname, "../../shared/models/ts/index.ts"),
      "@shared-contracts": path.resolve(__dirname, "../../shared/contracts/ts/contracts.ts"),
    },
  },
});
