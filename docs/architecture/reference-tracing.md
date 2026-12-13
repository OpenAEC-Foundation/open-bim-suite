# Tracing a measured reference

Open one reference file in BIM Modeller. Leave its placement unchanged.
Choose **Project → Trace reference** and open the survey JSON. Each import
is one undo step. Save as IFCX to keep the editable elements and the
remaining reference geometry together.

The survey must supply the measured sketches. For example, a wall with a
window opening and a floor can be described as follows. Replace the example
identifiers, level names and dimensions with those of the open file.

```json
{
  "source": "building.ifc",
  "items": [
    {
      "name": "North wall", "level": "00", "refs": ["wall-id"],
      "bounds": [[0, 3.9, 0], [6, 4.1, 3]],
      "sketch": {
        "kind": "wall", "start": [0, 4], "end": [6, 4],
        "base": 0, "height": 3, "thickness": 0.2,
        "openings": [{"along": 1, "sill": 0.9, "width": 2, "height": 1.4}]
      }
    },
    {
      "name": "Ground floor", "level": "00", "refs": ["floor-id"],
      "bounds": [[0, 0, -0.25], [6, 4, 0]],
      "sketch": {
        "kind": "floor", "top": 0, "thickness": 0.25,
        "contours": [{"outline": [[0, 0], [6, 0], [6, 4], [0, 4]]}]
      }
    }
  ]
}
```

Coordinates and dimensions are in metres. Use the same coordinate system as
the loaded geometry. Each floor contour has an outline and optional `holes`
(a list of rings). Omit the repeated closing vertex. Disconnected contours
become separately editable floors.

| Sketch kind | Additional fields |
| --- | --- |
| `frame` | `at` (XYZ), `rotation` in radians, `size` (width, depth, height), `opening` (`door` or `window`), optional `mirrored` |
| `facade` | `start`, `end` (XY), `base`, `height`, `member` (width, depth), `panel` thickness and `grid` with `along` and `up` offsets from the frame axes |
| `member` | `upright`, optional `profile` and optional `pile` for upright elements. The member axis is fitted to the mesh. |

`refs` contains one GlobalId, or a group of GlobalIds for a facade.
`bounds` gives the minimum and maximum XYZ of the combined **source** mesh.
The importer skips missing references, bounds differing by more than 5 mm
and members that cannot be fitted. The bounds check guards against a
different reference revision. Check the accuracy of the sketches separately.
Duplicate assignments, unknown levels and failures to build the model
cancel the batch. The original source file stays unchanged.
