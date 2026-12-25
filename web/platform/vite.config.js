import { isProjectNode } from "./src/schema.js";
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

// On this computer the page keeps a project file itself: a PUT of /projects/<name>.project.ifcx
// writes that file in public/projects/, when it is there and what comes is a project file. On the
// platform the environment it runs in keeps the files.
const keepsProjects = () => ({
  name: "keeps-projects",
  configureServer(server) {
    const folder = join(dirname(fileURLToPath(import.meta.url)), "public", "projects");
    // a program on this computer (Open Geotechniek Studio) reads the projects and pushes a model
    // into one: the models and documents of a project are files in its folder
    server.middlewares.use((request, response, next) => {
      const path = decodeURIComponent((request.url ?? "").split("?")[0]);
      if (!path.startsWith("/projects/")) return next();
      response.setHeader("Access-Control-Allow-Origin", "*");
      response.setHeader("Access-Control-Allow-Methods", "GET, PUT, OPTIONS");
      response.setHeader("Access-Control-Allow-Headers", "Content-Type");
      if (request.method === "OPTIONS") {
        response.statusCode = 204;
        return response.end();
      }
      const pushed = /^[/]projects[/]([a-z0-9-]+)[/]([^/\:*?"<>|]+[.](?:ifcx|ifccad|ifc|pdf|dxf|dwg|html|geojson|samjson))$/i.exec(path);
      if (request.method !== "PUT" || !pushed || pushed[2].includes("..")) return next();
      const target = join(folder, pushed[1]);
      if (!existsSync(join(folder, `${pushed[1]}.project.ifcx`))) {
        response.statusCode = 404;
        return response.end("no such project");
      }
      mkdirSync(target, { recursive: true });
      const parts = [];
      request.on("data", (part) => parts.push(part));
      request.on("end", () => {
        writeFileSync(join(target, pushed[2]), Buffer.concat(parts));
        response.statusCode = 204;
        response.end();
      });
    });
    server.middlewares.use((request, response, next) => {
      const name = /^[/]projects[/]([A-Za-z0-9._-]+[.]project[.]ifcx)$/.exec(decodeURIComponent((request.url ?? "").split("?")[0]))?.[1];
      if (request.method !== "PUT" || !name) return next();
      const parts = [];
      request.on("data", (part) => parts.push(part));
      request.on("end", () => {
        try {
          const text = Buffer.concat(parts).toString("utf8");
          const file = JSON.parse(text);
          if (!existsSync(join(folder, name)) || !file.data?.some(isProjectNode)) throw new Error("not a project file of this folder");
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
// Its addresses are relative (`base`), so that it also runs from a folder of its own, as in the
// werkplek of a SuperCloud environment (see src/werkplek.js).
export default defineConfig({
  base: "./",
  plugins: [react(), keepsProjects()],
  server: { port: 5180, strictPort: true },
});
