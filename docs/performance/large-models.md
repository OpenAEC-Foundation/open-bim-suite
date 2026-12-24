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

What is left still grows with the model, about 8 ms for every thousand walls.

## Steps

- [x] What elements are found by is kept up to date for the element that changed (`bim_core::model::Index`).
- [x] Rooms are searched by place (`suite_modeller::spaces::regions`): the time grows with the number of walls, not its square.
- [ ] Rooms are searched again only around the walls that changed.
- [ ] A change set goes with every command, and the history, the layers and the lists take it (`keep_model_history` still compares all elements).
- [ ] The elements in a tree whose copies share all but the path to a change.
- [ ] The meshes of the view in pieces by place: a change uploads its own piece, not the layer (`viewer_layers_kept` puts whole layers together).
- [ ] A plan from kept pieces per element.
- [ ] A generated reference building, up to a million elements, measured with every release.
