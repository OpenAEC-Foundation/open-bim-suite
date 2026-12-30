# Frame budget baseline

The 120 fps criterion of the [BIM modeller design](../superpowers/specs/2026-11-06-bim-modeller-design.md) for camera-only navigation: at least 120 submitted frames per second and a p95 frame time of at most 8.33 ms, with the frames over 16.67 ms counted. It is hard on the reference PC with a discrete GPU. On integrated graphics the rule is no regression against this baseline.

## How to measure

```bash
cargo run --release -- --bench synthetic:100000 --throughput --frames 300
cargo run --release -- --bench test-models/test-kavel.skp --throughput --frames 300
cargo run --release -- --bench path/to/large.ifc --throughput --frames 300
```

`--throughput` renders offscreen at 1920x1080 with 4x MSAA in solid mode. It keeps two frames in flight, as a swap chain does, and runs three camera scenarios (orbit, pan, zoom) of 300 frames each. `synthetic:N` is a generated model of `N` boxes, each its own element, so the numbers do not depend on a private file. `WGPU_BACKEND` chooses the backend.

## Phase 0, 2026-11-06

Commit `1db9e34` with the synthetic model of the commit that adds this file. The reference PC is a laptop with an NVIDIA RTX 2000 Ada Generation Laptop GPU (discrete), Vulkan.

| Model | Triangles | Scenario | fps | p95 (ms) | max (ms) | over 16.67 ms | Criterion |
|---|---:|---|---:|---:|---:|---:|---|
| `synthetic:100000` (100 000 elements) | 1 200 000 | orbit | 749 | 1.85 | 5.53 | 0 | pass |
| | | pan | 741 | 1.43 | 4.60 | 0 | pass |
| | | zoom | 663 | 1.69 | 3.58 | 0 | pass |
| `test-models/test-kavel.skp` | 110 956 | orbit | 4157 | 0.30 | 1.03 | 0 | pass |
| | | pan | 4136 | 0.28 | 1.07 | 0 | pass |
| | | zoom | 3859 | 0.32 | 0.98 | 0 | pass |
| A 194 MB IFC 4 model (21 layers, not in the repository) | 1 660 342 | orbit | 374 | 3.20 | 8.15 | 0 | pass |
| | | pan | 354 | 3.49 | 5.47 | 0 | pass |
| | | zoom | 332 | 4.27 | 6.25 | 0 | pass |

## Phase 1, 2026-11-06

Selection and hiding go through the flags of the units texture, so the bench now uploads the units of every element, as the app does, and adds two scenarios: orbit with every element selected, and orbit with every second element hidden. It also times `Hide` of every element in the app's `update`, against the 8.33 ms of one frame. Same reference PC, branch `feat/selection-visibility`.

| Model | Scenario | fps | p95 (ms) | max (ms) | over 16.67 ms | Criterion |
|---|---|---:|---:|---:|---:|---|
| `synthetic:100000` | orbit | 912 | 1.23 | 2.45 | 0 | pass |
| | pan | 1006 | 1.10 | 2.32 | 0 | pass |
| | zoom | 909 | 1.26 | 2.74 | 0 | pass |
| | orbit, all selected | 906 | 1.37 | 4.15 | 0 | pass |
| | orbit, half hidden | 1268 | 0.87 | 1.91 | 0 | pass |
| | hide 100 000 elements in `update` | | 2.95 | | | pass |
| `test-models/test-kavel.skp` | orbit | 2858 | 0.85 | 1.36 | 0 | pass |
| | orbit, all selected | 2679 | 0.94 | 1.02 | 0 | pass |
| | orbit, half hidden | 2696 | 0.93 | 2.49 | 0 | pass |
| | hide 235 elements in `update` | | 0.03 | | | pass |
| The 194 MB IFC 4 model | orbit | 400 | 3.41 | 6.33 | 0 | pass |
| | orbit, all selected | 350 | 3.67 | 8.31 | 0 | pass |
| | orbit, half hidden | 442 | 2.82 | 4.44 | 0 | pass |
| | hide 1 368 elements in `update` | | 0.23 | | | pass |

The first measurement of hiding 100 000 elements took 8.78 ms and failed. Hashing the keys of the hidden set was most of it; a faster hash (`units::KeyHasher`) brought it to 2.95 ms.

## Reference models and integrated graphics, 2026-11-06

Commit `176114c`, the setup of Phase 1 (units uploaded). `O3V_BENCH_GPU=low` selects the integrated GPU of the same laptop, an Intel RaptorLake-S Mobile Graphics Controller (Vulkan). The reference models now cover every renderer path the spec names:
- `synthetic:100000`;
- `test-models/test-kavel.skp`;
- `37_model.ifc`, 194 MB, IFC 4;
- `Example File Location Analysis.rvt`, 87 MB, 3 075 578 triangles;
- `warmoeskade-047.e57`, a 234 MB scan of 5 124 788 points.

Only the first two are in the repository. The table gives fps and p95 frame time in ms per camera scenario.

| Model | GPU | orbit | pan | zoom | orbit, all selected | orbit, half hidden | Criterion |
|---|---|---|---|---|---|---|---|
| `synthetic:100000` | discrete | 843, 1.44 | 875, 1.41 | 856, 1.21 | 852, 2.01 | 1155, 0.98 | pass |
| | integrated | 44, 29.05 | 47, 23.84 | 39, 27.72 | 43, 31.49 | 146, 8.69 | fail |
| `test-kavel.skp` | discrete | 4169, 0.26 | 4248, 0.27 | 3839, 0.30 | 3926, 0.32 | 3938, 0.32 | pass |
| | integrated | 422, 3.96 | 474, 2.76 | 440, 3.93 | 475, 3.18 | 484, 3.36 | pass |
| `37_model.ifc` | discrete | 364, 4.49 | 363, 4.47 | 331, 5.58 | 376, 5.37 | 458, 4.99 | pass |
| | integrated | 75, 14.55 | 74, 14.37 | 70, 15.61 | 76, 14.10 | 81, 13.50 | fail |
| `Example File Location Analysis.rvt` | discrete | 411, 2.70 | 468, 2.27 | 455, 2.46 | 431, 2.42 | 465, 2.29 | pass |
| | integrated | 60, 20.19 | 61, 21.50 | 63, 17.94 | 65, 16.53 | 65, 17.15 | fail |
| `warmoeskade-047.e57` | discrete | 125, 10.37 | 136, 9.16 | 140, 8.78 | | | **fail** |
| | integrated | 18, 59.78 | 17, 60.81 | 17, 64.35 | | | fail |

- **The point cloud misses the criterion on the reference PC.** The fps are above 120, but the p95 is 8.8 to 10.4 ms, and the orbit and pan runs each have one frame over 16.67 ms. Drawing point clouds needs renderer work, in a plan of its own, as Phase 0 requires.
- **Integrated graphics:** these rows are the baseline for the rule "no regression against the baseline". They were measured with the Phase 1 code; the Phase 0 code was not measured on this GPU.
- **Times in `update` vary with the laptop's state.** Here the times for 100 000 elements were:
  - box select of everything: 16.93 ms (7.16 to 7.61 ms in three earlier runs);
  - isolate one: 10.47 ms (5.38 to 5.66 ms earlier);
  - hide everything: 5.51 ms (2.65 to 2.96 ms earlier).

  On the integrated GPU's run they were 14.56, 10.39 and 5.17 ms. Hiding stays within one frame; box selecting and isolating 100 000 elements take one to two frames. The models of a few thousand elements stay below 0.5 ms. Run the same commands on a computer with integrated graphics only and add its rows here; later phases compare against them.

## Only what shows, 2026-12-24

A project of the Modeller, a building with all its reinforcement (3 414 elements, 28 536 923 triangles, not in the
repository), on the NVIDIA laptop GPU at 1920x1080 with the edges on (`O3V_BENCH_EDGES=1`, `O3V_BENCH_FRAMES=1`,
`--throughput --frames 60`; other builds ran beside it). `O3V_NO_OCCLUSION=1` draws everything, as before.

| Scenario | everything, fps | only what shows, fps | p95 before (ms) | p95 now (ms) |
|---|---:|---:|---:|---:|
| orbit | 21 | 139 | 51.56 | 9.20 |
| pan | 20 | 100 | 51.97 | 11.70 |
| zoom | 19 | 97 | 53.21 | 12.12 |
| orbit, all selected | 20 | 102 | 51.78 | 12.31 |
| orbit, half hidden | 26 | 119 | 39.39 | 10.08 |

A frame went from 28.4 to 5.2 million triangles and from 17.7 to 2.9 million edges. Three things do it:

- **Bars in their concrete.** Some 22 million of the triangles are bars that lie wholly in concrete. When an
  element is made it is worked out which bars lie wholly within its body (`embedded.rs`, `Layer::inside`); the view
  leaves them out, and does not send them to the graphics card, until that body is cut, seen through, moved apart or
  switched off.
- **What lies behind something.** After the opaque surfaces the graphics card is asked, for the box round every part,
  whether any pixel of it would show (`hidden.rs`); the next frames leave out what did not. Alone this gave 37 fps: a
  box round the bars of a round pile sticks out of the pile, so it does not see that the bars do not show.
- **Edges and patterns** go with the parts that are drawn, not with the whole model.

In the first four scenarios one frame of the 60 still took over 16.67 ms (20.7 at most).

With the model cut to its middle half by a section box, its cut faces filled (`O3V_BENCH_CUT=1`):

| Scenario | everything, fps | only what shows, fps | p95 before (ms) | p95 now (ms) |
|---|---:|---:|---:|---:|
| orbit | 17 | 288 | 68.61 | 4.12 |
| pan | 16 | 309 | 67.03 | 3.38 |
| zoom | 15 | 304 | 69.96 | 3.81 |
| orbit, all selected | 14 | 334 | 77.02 | 3.20 |
| orbit, half hidden | 18 | 424 | 59.07 | 2.72 |

Parts the cut takes away whole are not drawn, and a cut face is filled by the bodies that go through it alone, not by
the whole model once for every face.

On the integrated graphics of the same laptop (`O3V_BENCH_GPU=low`, 30 frames), with only what shows: orbit 32, pan 31
and zoom 31 fps for the whole model (p95 34 to 40 ms), and 44, 42 and 41 fps with the cut. That is above the 30 fps
aimed at on average, but not yet in every frame.

Opening the same project from its file until the first picture took 13.0 s and takes 6.2 to 7.4 s: the volume of a body is
worked out from its triangles once, a joint between two elements is made once and kept, the layers are made beside each
other, and the tables of bars use the bars already counted.

## Less for every frame, 2026-12-26

A generated building of many parts (`the_cost_of_a_frame` in `src/platform/bench.rs`: ten layers of 10 000 boxes behind
facades with windows, 1.2 million triangles) at 1920x1080. The middle of 60 frames, one at a time; optimised build of the
view with debug checks, on the graphics card that `wgpu` gives first, once before and once after, with other work on the
computer.

| | Processor, before | now (ms) | Whole frame, before | now (ms) | Questions, before | now |
|---|---:|---:|---:|---:|---:|---:|
| turning | 1.75 | 1.11 | 3.49 | 2.08 | 4 096 | 1 816 |
| turning, edges | 1.85 | 1.05 | 3.81 | 2.32 | 4 096 | 1 821 |
| turning, edges, cut and filled | 2.99 | 1.07 | 5.92 | 2.56 | 4 096 | 1 274 |
| at rest, edges, the window drawn again | 0.72 | 0.04 | 2.82 | 0.12 | 0 | 0 |

- **At rest the picture is kept.** The window is drawn again for a button under the pointer or a line being drawn. When
  nothing of the scene changed, its last picture is copied.
- **Fewer questions about what is hidden.** Every frame asked about every part, up to the 4 096 a frame can ask.
  While the view moves, hidden parts share a question by at most eight and those that show are asked about in turns.
  A pause or rest asks about each part.
- **A selection keeps the answers**, and what a section leaves of the parts is worked out once a cut.
- **Depth before colour.** Without a section and without see-through elements the shaders throw no pixel away, so
  that what lies behind something is not coloured first.
- **Shadows that are off take no memory**: two depth textures as large as the view are only made with them.

What each of these gives apart was not measured, nor the integrated GPU and the browser. The pictures are the same to the
pixel as those of a view drawn for the first time.

## Opening an IFC file that is made for it

20 000 elements in an IFC file of 59 MB (1.09 million triangles, 52 MB of geometry and properties), written by the
test itself, on the thread that asks and with the others helping. Test build (our own crates with `opt-level = 1`), the
least of three times, with other programs at work on the same computer:

| | On one thread (ms) | On all (ms) | Held at most (MB) |
|---|---|---|---|
| Reading the file | 4172 | 2849 | 165 |
| One scene of four of them | 729 | 388 | 231 |
| The window takes that scene | 431 | 160 | 45 |
| Its triangles in chunks, for the first frame | 185 | 49 | 95 |

The scene itself is 228 MB of what is held. It is made of layers that were ready in their own files; making them ready
again (103 ms on all threads, 291 on one) is no longer done. The kernel that makes the shapes has threads of its own, also
in the first column. With `opt-level = 2` for our own crates an earlier run took 1325 ms for the file, 134 ms for the
scene, 43 ms for the window and 27 ms for the chunks: only times of one run say something of each other. Not measured:
the same steps with the code from before, a real project, the browser.

`cargo test -p open-3d-viewer --lib opening_time -- --ignored --nocapture`

## Zooming a sheet

The heaviest sheet of the same project (a plan of a whole storey, with 55 grid lines and its dimensions) zooming by itself,
debug build, while another program was being compiled on the same computer:

| | Frames a second | Cut lines (ms) | Other drawing (ms) | Letters (ms) |
|---|---|---|---|---|
| made again at every step (`O3V_PLAIN=1`) | 4 to 6 | 121 to 227 | 9 to 19 | 0.4 to 5.5 |
| kept while it moves | 50 to 57 | 1.2 to 1.3 | 2.9 to 3.2 | 0.3 |

Measured with `O3V_FRAME_LOG=zoom` and the sheet open. Wheel steps sent through the remote control show fewer frames:
each of them builds the window once more to find what lies under the point, which a real wheel does not.

## Clash runs, 2026-12-30

The run the Validator starts with the tests of a new project (`how_long_the_clash_run_of_a_file_takes`, `fast` profile, with
other work on the computer). Both projects stop at the 5 000 clashes a test keeps. "Before" is the figure the issue
was opened with; "kept" is after a test that stops at that limit keeps what it found.

| Project | Before | First run | The same again, not kept | The same again, kept |
|---|---:|---:|---:|---:|
| Coordination file, 118 models, 574 384 elements, shown with 15.7 million triangles | 160 to 213 s | 14.5 s | 7.4 s | 1.3 s |
| IFC of a school, 1.5 million triangles | 1.8 s | 1.0 s | 0.8 s | under 0.05 s |
| Generated, 100 000 elements, one test (12 403 clashes, no limit) | | 0.17 s | | 0.04 s |

What is left of the second run of the coordination file is making the solids of its elements again: a project of more than
12 million triangles does not keep them between runs, to leave the memory to the project.
