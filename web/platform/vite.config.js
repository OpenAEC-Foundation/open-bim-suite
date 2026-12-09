import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import { existsSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

// On this computer the page keeps a project file itself: a PUT of /projects/<name>.project.ifcx
// writes that file in public/projects/, when it is there and what comes is a project file. On the
// platform the environment it runs in keeps the files.
const keepsProjects = () => ({
  name: "keeps-projects",
  configureServer(server) {
    const folder = join(dirname(fileURLToPath(import.meta.url)), "public", "projects");
    server.middlewares.use((request, response, next) => {
      const name = /^[/]projects[/]([A-Za-z0-9._-]+[.]project[.]ifcx)$/.exec(decodeURIComponent((request.url ?? "").split("?")[0]))?.[1];
      if (request.method !== "PUT" || !name) return next();
      const parts = [];
      request.on("data", (part) => parts.push(part));
      request.on("end", () => {
        try {
          const text = Buffer.concat(parts).toString("utf8");
          const file = JSON.parse(text);
          if (!existsSync(join(folder, name)) || !file.data?.some((n) => n.attributes?.["openaec::project"])) throw new Error("not a project file of this folder");
          writeFileSync(join(folder, name), text);
          response.statusCode = 204;
          response.end();
        } catch (e) {
          response.statusCode = 400;
          response.end(String(e.message ?? e));
        }
      });
    });
  },
});

// The platform page. The viewer (the suite built for the web) is served as static files from
// public/viewer/, the sample models from public/models/ (see README.md).
export default defineConfig({
  plugins: [react(), keepsProjects()],
  server: { port: 5180, strictPort: true },
});
