// The names and the release of the shared IFCX schema (github.com/OpenAEC-Foundation/ifcx-schema)
// a project file is written by. The suite has the same release in `bim_library::schema`.

/** The attribute of the project's node. */
export const PROJECT = "o3v::project";
/** The name it had before, which another program has for something else: read, never written. */
const LEGACY_PROJECT = "openaec::project";
/** The import of the schema's release. */
export const SCHEMA = "https://github.com/OpenAEC-Foundation/ifcx-schema/releases/download/v2026.52.1/openaec.ifcx";

/** Whether a node is that of the project, under its name or the one of before. */
export const isProjectNode = (node) => Boolean(node?.attributes?.[PROJECT] ?? node?.attributes?.[LEGACY_PROJECT]);

/**
 * A project file as it is written today: the project under its name, and the release of the
 * schema in its imports, before the nodes. A file that names imports of its own keeps them.
 */
export function current(file) {
  const { header, imports, schemas, data, ...rest } = file;
  const nodes = (data ?? []).map((node) => {
    if (!node.attributes?.[LEGACY_PROJECT] || node.attributes[PROJECT]) return node;
    const { [LEGACY_PROJECT]: project, ...others } = node.attributes;
    return { ...node, attributes: { [PROJECT]: project, ...others } };
  });
  return { header, imports: imports?.length ? imports : [{ uri: SCHEMA }], schemas: schemas ?? {}, ...rest, data: nodes };
}
