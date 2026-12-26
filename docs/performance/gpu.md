# What more the GPU can do

A study, not a plan: which work the processor does now could go to the GPU, what that asks of the
machine, and what to measure before any of it is built. Frame rates come from the
[baseline](baseline.md); how fast an edit must be stands in [Editing very large models](large-models.md).
Where no measurement exists yet, this page says so.

## In short

| Work, now on the processor | To the GPU? | Why |
|---|---|---|
| Hidden lines of drawings | **Yes, first** | It already works with a depth image. The GPU makes that image in its own way, without compute shaders, so also in the browser. |
| Edges of a drawing against that image | Yes, after it | Needs compute shaders, or the image read back and walked on the processor. |
| Sorting a splat scene | Yes, where there is compute | A sort per camera move. The browser build keeps the present one. |
| Leaving out what is hidden | **Yes, done** | The card is asked per part whether it shows; see [the measurement](baseline.md#only-what-shows-2026-12-24), and [with fewer questions](baseline.md#less-for-every-frame-2026-12-26). |
| Culling and level of detail | Where the integrated GPU is short of time | Culling per chunk costs little now; the gain is in drawing fewer triangles, not in choosing them faster. |
| Cutting the model by a plane | Not first | A cut must become closed outlines. That part does not lend itself to the GPU. |
| Feature edges | No | Worked out once a mesh; better kept than made faster. |
| Picking and snapping | No | A ray against boxes takes far less than a frame, and an answer from the GPU comes a frame later. |
| Box selection | No | One to two frames for 100 000 elements; an index by place solves it for any number. |
| Clashes | No | The boxes throw out nearly every pair. What is left needs double precision. |
| Reading files | No | Unpacking and parsing. Only what follows, making normals and bounds, could move, and that is not where the time goes. |

## Each in turn

### Drawings: cuts and hidden lines

`bim-projection` draws the faces beyond the cut into a depth image of 2048 pixels along its longer
side, nearest first, spread over the cores. Then it walks every edge through that image, less than a pixel at a
time, and keeps the runs that show.

The first half is what a GPU is made for. The steps would be:

1. The meshes are in GPU memory for the 3D view already. A second pass draws them flat, from the side of the
   drawing, into a depth texture and a texture with the slope of each face (the walk needs it to tell an edge
   from its own face).
2. Both are copied back. At 2048 × 2048 with 8 bytes a pixel that is 32 MB, once a drawing.
3. The walk stays as it is, and so does what the drawing looks like.

This needs no compute shaders, so it holds for WebGL2 as well. Colour textures of floats need an extension
there; depth packed into bytes does not.

What to watch:

- **The result must stay the same drawing.** The GPU picks pixels by its own rule. The comparison is a test
  that draws the same building both ways and finds no line that comes or goes by more than a pixel.
- **Drawings are also made without a window**, on servers without a GPU. The present code stays as
  the way for those; it is not replaced.
- **An edited drawing is not a new drawing.** A change of one wall should redo that wall's part. That gains more for
  whoever is drawing than a faster whole, and is a step of its own in the page on large models.
- **The views of all sheets, cut ahead**, gain most: many whole drawings at a time.

The walk itself can follow in a compute shader: every edge is on its own, the result is a short list of
runs. Only worth it when the measurement shows the walk to take a large share.

The cut (which faces does the plane cross, and with what outline) is cheap per triangle, but the segments must be joined
to closed outlines per element and material. That is bookkeeping. The gain is in finding the triangles by
place, on the processor.

### Picking, snaps and box selection

A ray goes through the boxes of blocks of 128 triangles. The alternative is a picture with the number of the
element in every pixel, read back under the cursor. It answers a frame later, takes a second drawing of the
model, and gives no exact point, which measuring and snapping need. In the browser reading back holds up
the page. It has one use: selecting only what is *seen* in a box, which the present way cannot tell.

### Clashes

The Collaborator lays a grid over the boxes and compares triangles only where boxes meet. A
clash is told in millimetres at coordinates of hundreds of metres, where single precision has too little
to spare, and shaders have no doubles on most machines. More cores and a kept index per model gain
more, and work everywhere.

### Point clouds and splats

- A cloud of 5.1 million points misses the target on the reference PC (125 to 140 fps, but a p95 of 8.8 to 10.4 ms) and
  runs at 17 to 18 fps on its integrated GPU. This is the one case where drawing itself is too slow. The answer is a tree of points, of
  which only what the pixels ask for is drawn. That is choosing on the processor and streaming; no compute.
- Splats are sorted on the processor whenever the view turns. A sort in a compute shader keeps the
  order in GPU memory. To be measured first: how long the sort holds up a frame at one, three and six million splats.

## The browser

The web version uses WebGL2, the only choice that works in every browser today. Its limits, as `wgpu` gives them: no
storage buffers, no compute shaders, textures of 2048 guaranteed and uniform blocks of 16 KB.

WebGPU has all of that and is on its way (state of October 2026, from the overview of the working group):

| Browser | Where it is on by default |
|---|---|
| Chrome, Edge | Windows on x64, macOS and ChromeOS from 113; Android 12 from 121; Linux on newer Intel GPUs from 144 and with NVIDIA under Wayland from 147 |
| Firefox | Windows from 141; macOS on Apple processors from 145, all from 147; not on Linux or Android |
| Safari | 26, on macOS, iOS and iPadOS |

It works only on pages served over HTTPS. So WebGPU can be a second way, tried first and with WebGL2 behind it, but nothing may *depend* on it
for some years. That is the reason to begin with the depth image, which both have.

## Which GPU, and none

- **Two GPUs.** On Windows the app asks for the fast one. With an Intel GPU it takes DirectX 12 before OpenGL, because
  of flicker with Vulkan there. `WGPU_POWER_PREF`, `WGPU_BACKEND` and `--gpu-backend` overrule it; `gpu.log` tells what was chosen.
- **In the settings** (General, 3D view) stands which GPU draws, and whether a faster one is there that is not used.
- **No usable GPU.** The interface then draws on the processor; the 3D view needs an adapter. A software adapter
  (Mesa's lavapipe on Linux, WARP on Windows) counts as one, so pictures can be made on a server. It is not
  meant to work with. Files, checks and drawings need none.
- **Rule for what is added:** each step to the GPU keeps the way without it, chosen when the app starts by what the adapter can do, and a test compares the two.

## Memory

A vertex takes 32 bytes, an index 4. A box, with corners per face, is 24 vertices and 36 indices: 912 bytes. So:

| Boxes | Triangles | On the GPU |
|---:|---:|---:|
| 100 000 | 1.2 million | 91 MB |
| 1 000 000 | 12 million | 912 MB |
| 2 000 000 | 24 million | 1.8 GB |

Reckoned, not measured; edges, textures and the units of the elements come on top. Layers go in parts of at most 256 MB, the
largest buffer `wgpu` promises. An integrated GPU shares the computer's memory, so there two million elements
compete with the model itself.

In the order of gain for effort:

1. **The same thing once.** Bolts, windows, chairs and profiles come back hundreds of times. Drawn from one mesh with a place each, a building with
   many of them takes a fraction.
2. **Smaller vertices.** A normal fits in 4 bytes instead of 12, a place in a chunk in 6 to 8 instead of 12: about half.
3. **Pieces by place.** The chunks that decide what is drawn could also decide what is in memory. This is the same step as uploading only
   the piece that was edited.
4. **Simplified shapes far away.** Last: buildings are mostly boxes, with little to simplify. Leaving out what is smaller than a
   pixel or two, as is done while the view moves, already takes most of it.

## What to measure first

`--bench` now measures drawing, hiding and selecting. To choose on measurements it needs, for each model and machine:

- [ ] a whole plan, section and elevation, apart: faces found, depth image, walk of the edges, outlines joined
- [ ] all sheets of a project cut ahead
- [ ] the sort of a splat scene
- [ ] picking and snapping under a moving cursor
- [ ] the memory in use on the GPU after loading
- [ ] a generated building with repeated parts, next to `synthetic:N`, which has none

Machines: the reference PC on both its GPUs, a desktop with a discrete AMD GPU, a Mac with an Apple processor, a computer with
only an integrated GPU, and the browser version on two of these.

## Order

1. The measurements above.
2. The depth image of drawings from the GPU, with the present one behind it.
3. The same mesh once, and smaller vertices: they help the integrated GPU, the browser and memory at the same time.
4. A tree for point clouds.
5. WebGPU in the browser beside WebGL2; after that the walk of the edges and the splat sort as compute shaders.

Step 2 goes ahead only if the depth image turns out to take a large part of a drawing's time.
