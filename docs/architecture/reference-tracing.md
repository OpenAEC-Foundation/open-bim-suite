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
| `fitted_member` | `start` and `end` (XYZ) and a `profile`. Requires a fitted form. |
| `trim` | `at` (XYZ, bottom centre), `rotation` in radians and `size` (width, depth, height). Requires a fitted form. |

On a facade, use `grid.panels` entries of the form `[column, row, "open"]`
to keep empty bays clear. Column and row indices start at zero. Set
`grid.open_base` to true for a frame without a bottom rail.

## Measured end cuts

For walls, fitted members and trims an item can carry a `fitted` object
beside `sketch`. Supply `vertices` as triples in the unit cube and
`triangles` as zero-based triples of vertex indices, facing outwards.
The shell must close with a positive volume. Its reconstructed bounds
must agree with the source within 5 mm.

The coordinates follow length, thickness and height for walls, length
and the two profile axes for members, and the three local dimensions for
trim. Changing the host size scales the measured details proportionally.
The measured recesses stay part of the shape. They are not independent
opening parameters. Check any fixed-size recesses again after resizing.

`refs` contains one GlobalId, or a group of GlobalIds for a facade.
`bounds` gives the minimum and maximum XYZ of the combined **source** mesh.
The importer skips missing references, bounds differing by more than 5 mm
and members that cannot be fitted. The bounds check guards against a
different reference revision. Check the accuracy of the sketches separately.
Duplicate assignments, unknown levels and failures to build the model
cancel the batch. The original source file stays unchanged.

## Place a similar wall

Select one wall in BIM Modeller. Press **C** then **S** and click two
points for a fresh wall. Its thickness, height setting and base offset
follow the selected wall. Instance cuts and openings stay with the
original. For a straight reference wall without a wall definition, the
tool estimates the dimensions from its geometry and leaves the source in place.
