# Editing very large models

The aim: changing one wall costs the same in a model of two million elements as in one of two hundred. What a change costs follows what it touches, not how much there is.

| | Target, at a million elements |
|---|---|
| One local change, until the view shows it | under 16 ms |
| Taking a step back | under 1 ms, and what it shows as a local change |
| A plan after a change in it | under 16 ms |

## The rules

1. **The elements are the truth.** Everything else (what elements are found by, meshes, rooms, plans, lists) is worked out from them and may be thrown away.
2. **What is worked out knows what it was worked out from.** A change makes again only what read the elements it changed, the neighbours it reaches included. Neighbours are found by place, never by going through all elements.
3. **A change says what it changed.** What follows from it is told which elements came, went and changed; it does not lay the old model beside the new one to find out.
4. **A copy costs nothing.** A step to go back to shares everything that did not change.
5. **Working it all out anew is the test.** For each thing kept up to date there is a test that makes many changes and compares the result with the same thing made from nothing.

## Where the time goes

Walls in one storey without rooms, over the HTTP interface of a debug build (the crates of the model optimised), 2026-12-24. The time of one step, the view's data included:

| Walls | Move one | Take it back | Add one |
|---:|---:|---:|---:|
| 500 | 29 ms | 28 ms | 28 ms |
| 2 000 | 128 ms | 121 ms | 138 ms |
| 8 000 | 2 650 ms | 2 835 ms | 2 626 ms |

At 4 000 walls, about 90 % of a step went to finding the rooms: every wall was laid beside every other.

With the first two steps below done:

| Walls | Move one | Take it back | Add one |
|---:|---:|---:|---:|
| 500 | 11 ms | 13 ms | 9 ms |
| 2 000 | 18 ms | 18 ms | 19 ms |
| 8 000 | 64 ms | 60 ms | 61 ms |
| 17 500 | 144 ms | 141 ms | 156 ms |

With what elements are found by, what differs and the rooms kept in pieces (2026-12-26), as the test `how_long_an_edit_of_many_walls_takes` measures it in the app itself (a debug build with the crates of the model optimised, no HTTP; the middle one of five times, so not to be laid beside the tables above one to one):

| | Move one | Take it back | Add one | Move a hundred |
|---|---:|---:|---:|---:|
| 500 walls | 5 ms | 5 ms | 5 ms | 8 ms |
| 2 000 walls | 9 ms | 9 ms | 9 ms | 12 ms |
| 8 000 walls | 25 ms | 26 ms | 25 ms | 28 ms |
| 17 500 walls | 44 ms | 42 ms | 42 ms | 46 ms |
| 2 200 walls round 1 000 rooms, 10 storeys | 16 ms | 16 ms | 8 ms | 31 ms |
| 17 600 walls round 8 000 rooms, 80 storeys | 102 ms | 99 ms | 50 ms | 161 ms |

The same test gave 99 ms for one of 17 500 loose walls while all rooms of a storey were still searched again. What is left still grows with the model, about 2.5 ms for every thousand walls: a layer in which one element changed is put together whole, its boxes and units are made again, and the properties of all elements are copied into the scene. Where a room changes, the layer of all spaces is made again: that is the other half of the last row.

A value typed in the properties pane (2026-12-28), as the test `how_long_a_typed_value_takes_in_a_large_model` measures it in the same way. The model changes when the value is taken (Enter, Tab or leaving the field), and not at every character. "Used at once" is what every character took while the model still followed the typing:

| | A character | Taken with Enter | Taken back | Used at once |
|---|---:|---:|---:|---:|
| 1 944 elements, a height | 0.15 ms | 46 ms | 39 ms | 47 ms |
| 1 944 elements, a bar spacing | 0.15 ms | 46 ms | 39 ms | 48 ms |
| 17 496 elements, a height | 0.15 ms | 389 ms | 445 ms | 407 ms |
| 17 496 elements, a bar spacing | 0.15 ms | 382 ms | 370 ms | 359 ms |

## Steps

- [x] What elements are found by is kept up to date for the element that changed (`bim_core::model::Index`).
- [x] Rooms are searched by place (`suite_modeller::spaces::regions`): the time grows with the number of walls, not its square.
- [x] Rooms are searched again only in the group of walls a change reaches (`suite_modeller::spaces::kept`). Walls that all hang together, as those of one storey do, are still one group.
- [ ] The spaces shown in pieces: one room changed makes the layer of all of them again.
- [x] The elements in pieces that copies share (`bim_core::model::store`): a copy, a step of the history and what differs between two models cost what changed (`Model::differing`).
- [ ] What differs goes on to all that follows an edit: the lists of piles, bars, bolts and planks, and the properties in the scene, still go through all elements.
- [ ] The meshes of the view in pieces by place: a change uploads its own piece, not the layer (`viewer_layers_kept` puts whole layers together).
- [ ] A plan from kept pieces per element.
- [ ] A generated reference building, up to a million elements, measured with every release.
