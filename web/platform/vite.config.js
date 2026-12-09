import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// The platform page. The viewer (the suite built for the web) is served as static files from
// public/viewer/, the sample models from public/models/ (see README.md).
export default defineConfig({
  plugins: [react()],
  server: { port: 5180, strictPort: true },
});
