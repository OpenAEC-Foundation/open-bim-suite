// Makes the icon sprite of the page, public/icons/platform.svg, from the OpenAEC B2 icons of the
// Blueprint repository: the icons named below, each in 16 and 24 px, taken from the sprites the
// Blueprint keeps for the web (web/icons/*.svg).
//
//   node icons.mjs "<path to the OpenAEC-Blueprint repository>"
import { readdirSync, readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const blueprint = process.argv[2];
if (!blueprint) throw new Error("give the path to the OpenAEC-Blueprint repository");

export const ICONS = [
  "view.fit", "view.isometric", "view.top", "view.front", "view.fit-selection", "view.grid", "view.saved", "view.saved-list",
  "object.hide", "object.show", "object.layers", "section.box", "section.clear", "measure.distance",
  "file.open", "file.import", "project.folder", "project.compare-reference", "panel.left", "panel.right", "panel.properties", "panel.model-tree", "panel.element-visibility",
  "ifc.validate", "ifc.compare-files", "validation.workspace", "team.add", "map.export-image", "pile.columns", "draw.dimension", "draw.text", "draw.coordinate", "panel.tags", "resource.level",
  "file.save", "file.download", "tree.collapse", "tree.expand", "budget.add-item", "list.item-add", "view.list", "view.search", "report.generate", "report.calculation-block", "project.properties", "project.option-set", "report.table-block", "report.appendix-add", "extension.install-file",
  "category.network", "edit.copy", "view.report-json",
  "ui.settings", "ui.help", "ui.refresh", "ui.close", "status.info", "status.success", "status.warning", "status.error", "status.pending",
];

const sprites = readdirSync(join(blueprint, "web/icons")).filter((f) => f.endsWith(".svg")).map((f) => readFileSync(join(blueprint, "web/icons", f), "utf8"));
const symbol = (id) => {
  for (const sprite of sprites) {
    const start = sprite.indexOf(`<symbol id="${id}"`);
    if (start >= 0) return sprite.slice(start, sprite.indexOf("</symbol>", start) + "</symbol>".length);
  }
  return null;
};
const parts = [];
const missing = [];
for (const icon of ICONS) {
  for (const size of [16, 24]) {
    const found = symbol(`i${size}-${icon}`);
    if (found) parts.push(found);
    else missing.push(`i${size}-${icon}`);
  }
}
mkdirSync(join(here, "public/icons"), { recursive: true });
writeFileSync(join(here, "public/icons/platform.svg"), `<svg xmlns="http://www.w3.org/2000/svg" style="display:none">\n${parts.join("\n")}\n</svg>\n`);
console.log(`${parts.length} symbols written${missing.length ? `; not in the Blueprint's web sprites: ${missing.join(", ")}` : ""}`);
