// What the page keeps on this computer for the proof: who may do what, the party and the group of
// each model, the saved views and the checking procedure. On the platform all of this is the
// server's, and the groups and parties belong in the project file.
import { useEffect, useState } from "react";

export function useStored(key, initial) {
  const [value, setValue] = useState(() => {
    try {
      const kept = localStorage.getItem(key);
      return kept ? JSON.parse(kept) : initial;
    } catch {
      return initial;
    }
  });
  useEffect(() => {
    try {
      localStorage.setItem(key, JSON.stringify(value));
    } catch {
      // a full or closed store: the page works on, and forgets on reload
    }
  }, [key, value]);
  return [value, setValue];
}

// The three levels of rights, from least to most.
export const ROLES = [
  { id: "kijker", name: "Viewer", may: "Look at models, versions, views and properties." },
  { id: "bijdrager", name: "Contributor", may: "Also: link models and new versions, group them, set the party of a model, start checks." },
  { id: "beheerder", name: "Admin", may: "Also: manage the users and their rights, and set the checking procedure." },
];
export const level = (role) => ROLES.findIndex((r) => r.id === role);
export const atLeast = (role, wanted) => level(role) >= level(wanted);

export const PARTIES = ["Unknown", "Structural engineer", "Architect", "MEP engineer", "Geotechnical engineer", "Contractor", "Steel supplier", "Pile supplier", "Concrete supplier", "Supplier", "Other"];

export const DEFAULT_USERS = [
  { id: "u1", name: "Admin (example)", role: "beheerder" },
  { id: "u2", name: "Modeller (example)", role: "bijdrager" },
  { id: "u3", name: "Client (example)", role: "kijker" },
];

export const DEFAULT_CHECKS = [
  { id: "clash", name: "Clashes between the models of different parties", on: true },
  { id: "georef", name: "Position: every model in the same place and at the same level", on: true },
  { id: "grids", name: "Grids and levels equal to the reference model", on: true },
  { id: "properties", name: "Required properties present (information delivery specification)", on: false },
  { id: "duplicates", name: "Duplicate elements", on: false },
];

// The status of a version: its name and the class that colours it. Project files may still hold
// the Dutch names.
export const STATUS = {
  Draft: "concept",
  Concept: "concept",
  "For review": "review",
  "Ter controle": "review",
  Final: "final",
  Definitief: "final",
  Superseded: "void",
  Vervallen: "void",
};

/** The statuses a file can have, and the one an older (Dutch) name stands for. */
export const STATUS_NAMES = ["Draft", "For review", "Final", "Superseded"];
export const statusName = (status) => STATUS_NAMES.find((name) => STATUS[name] === STATUS[status]) ?? status ?? "";
