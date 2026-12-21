# Linked design editors on Windows

Build the Modeller in the usual way. To add the two local editor processes to a
development build, run this from the repository root with the editors closed.

```powershell
node scripts/modeller-studios/build.mjs target/debug
```

The destination must be the directory containing the running copy of
`open-3d-viewer.exe`. If a launcher copies the Modeller into a session folder,
use that folder instead. Ship the two editor executables, `studios/` and
`WebView2Loader.dll` together. The development machine needs the WebView2 runtime.

The build uses installed frontend dependencies from the two Studio checkouts.
By default it looks in `~/Documents/GitHub` for `Open-Frame-Studio/ui` and
`open-stair-studio`. Override the repository roots with
`OPEN_FRAME_STUDIO_REPO` and `OPEN_STAIR_STUDIO_REPO`.
Run `npm run build:wasm` in the frame UI or set `OPEN_FRAME_STUDIO_WASM`
to a matching kernel folder containing `ofs_wasm.js`, `ofs_wasm_bg.wasm` and
`package.json`. Set `WEBVIEW2_LOADER` to override the loader DLL path.

## Check the connection

1. Open a scratch model. Choose Frame or Stair from the Model ribbon.
2. Cancel the independent window and check that the model has not changed.
3. Place a frame or stair from the active design.
   Pick the host or position for a frame, or the foot and direction for a stair.
4. Save as IFCX, reopen, select the element, and press Tab.
   Change a dimension and choose Update selected. Check that the original
   placement is retained and the element count stays the same.

The editor returns the selected design and its locally evaluated parts.
Stair Studio receives a read-only snapshot of nearby project geometry, limited
to 24,000 triangles within 12 m horizontally per axis and 6 m vertically.
For new stairs, position the 3D cursor first or use the centre of the view.
Existing stairs use their own foot and orientation. Project context is excluded
from the returned parts. Use Project context to toggle its visibility.

To check exported editor responses, put one placement response per JSON file in
a separate directory, set `STUDIO_DESIGNS` to it and run the ignored
`editor_examples_roundtrip` test.
