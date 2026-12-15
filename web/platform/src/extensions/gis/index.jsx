import React, { useState } from "react";

// The extension GIS: the map and the surroundings of the place the project has. The map is laid
// under the models, and the parcels and buildings around the place are fetched, from the pane
// beside the model. What the project file says of its place (`openaec::platform.georeference`:
// the national grid coordinates of the model's origin, its turn and the level of its zero) is
// shown with it.

function Gis({ project, run, ready }) {
  const [note, setNote] = useState(null);
  const [busy, setBusy] = useState(null);
  const place = project.source.data.find((n) => n.attributes?.["openaec::project"])?.attributes?.["openaec::platform"]?.georeference;
  const ask = async (what, command) => {
    setBusy(what);
    setNote(null);
    try {
      await run(command);
    } catch (e) {
      setNote(String(e.message ?? e));
    }
    setBusy(null);
  };
  return (
    <div className="gis-pane">
      <p className="picked">{project.location || "The place of the project"}</p>
      {place ? (
        <dl className="gis-place">
          <dt>Origin (RD)</dt>
          <dd>
            {Number(place.originX).toFixed(2)}, {Number(place.originY).toFixed(2)}
          </dd>
          <dt>Turned</dt>
          <dd>{Number(place.rotationDeg).toFixed(1)}°</dd>
          <dt>Level of zero</dt>
          <dd>NAP {Number(place.levelNap) >= 0 ? "+" : ""}{Number(place.levelNap).toFixed(2)} m</dd>
        </dl>
      ) : (
        <p className="hint">The project file does not say where the model lies; the map follows the place the model itself has.</p>
      )}
      <div className="place-actions">
        <button disabled={!ready || busy !== null} onClick={() => ask("map", "load_map")} title="Lays the map under the project, at the place the model has">
          {busy === "map" ? "Fetching…" : "Map"}
        </button>
        <button disabled={!ready || busy !== null} onClick={() => ask("surroundings", "load_surroundings")} title="Fetches the parcels and buildings around the place">
          {busy === "surroundings" ? "Fetching…" : "Surroundings"}
        </button>
      </div>
      {note && <p className="colour-error">{note}</p>}
      <p className="lead small">The surroundings kept with the project (a model of the ground, roads, buildings and parcels) are among its models, to switch on there.</p>
    </div>
  );
}

export default {
  id: "gis",
  name: "GIS",
  version: "0.1",
  publisher: "OpenAEC",
  description: "The map under the project and the parcels and buildings around its place, with where the model lies in the national grid.",
  tabs: [],
  panes: [{ id: "gis", name: "GIS", render: (props) => <Gis {...props} /> }],
};
