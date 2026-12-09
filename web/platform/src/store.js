// What the page keeps on this computer for the proof: who may do what, the party of each model,
// the saved views and the checking procedure. On the platform all of this is the server's.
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
  { id: "kijker", name: "Kijker", may: "Modellen, versies, views en eigenschappen bekijken." },
  { id: "bijdrager", name: "Bijdrager", may: "Ook: modellen en nieuwe versies koppelen, de partij van een model zetten, controles starten." },
  { id: "beheerder", name: "Beheerder", may: "Ook: gebruikers en hun rechten beheren, de controleprocedure vastleggen." },
];
export const level = (role) => ROLES.findIndex((r) => r.id === role);
export const atLeast = (role, wanted) => level(role) >= level(wanted);

export const PARTIES = ["Onbekend", "Constructeur", "Architect", "Staalleverancier", "Installateur", "Aannemer", "Overig"];

export const DEFAULT_USERS = [
  { id: "u1", name: "Beheerder (voorbeeld)", role: "beheerder" },
  { id: "u2", name: "Modelleur (voorbeeld)", role: "bijdrager" },
  { id: "u3", name: "Opdrachtgever (voorbeeld)", role: "kijker" },
];

export const DEFAULT_CHECKS = [
  { id: "clash", name: "Clash tussen de modellen van verschillende partijen", on: true },
  { id: "georef", name: "Ligging: elk model op dezelfde plek en hetzelfde peil", on: true },
  { id: "grids", name: "Stramienen en niveaus gelijk aan het referentiemodel", on: true },
  { id: "properties", name: "Verplichte eigenschappen aanwezig (informatieleveringsspecificatie)", on: false },
  { id: "duplicates", name: "Dubbele elementen", on: false },
];
