# Open BIM Suite, the next release

On top of [2026.52.1](v2026.52.1.md). The version number and the date come with the release.

## Modeller

- **Building**: spiral stairs and winders, shafts through all floors on their way, walls that stand
  on a sloped floor or roof, slabs that fall to drains, dormers on a sloping roof, and a mass study:
  one free body becomes floors, outer walls and roofs on the levels of the project. A floor below
  the ground says how much has to be dug out for it.
- **Changing**: match type (MA), search by number or GlobalId, a door or window to another wall, two
  elements kept flush, dimensions that divide equally or are locked and move what they hold on to,
  and a finish (paint, tiles) for each side of a wall or a slab.
- **Project**: building phases with what a view shows of them, properties a project asks of a kind,
  purge of types and materials nothing uses, own properties with planning and costs, base levels.
- **Drawings**: angles, circles, arc lengths, coordinates, slopes and revision clouds; a detail that
  repeats along a line; splines and filled areas; dependent views and a camera on a plan; labels on
  sections with a frame of their own; looks and level of detail per class and per view; surface
  hatches in elevations; drawing sets for sections.
- **Sheets**: a selection box, and Ctrl or Shift, pick several views, titles, texts and dimensions, which
  move and go as one. What is picked is blue.
- **Schedules** of one's own, with conditions, on a sheet and in Excel. Adding and removing views and
  schedules can be undone.
- **Building services**: bends, tees, reducers and offsets as the type of the run says, sizes from
  its type, systems with a name and a colour, connectors on object types, labels with inverts, and
  distribution boards with circuits, their schedule and the fill of cable trays. Dampers, valves,
  meters and pumps go into the run under the cursor; what the terminals take shows as flow and
  speed in every run, which can take the smallest size of its type for a highest speed; and one
  press makes the sleeves and openings where runs go through walls and floors.
- **Labels and colours**: a door's label in its swing, labels in the letters of a text type of the
  document, and a colour of one's own for each value of a colour scheme.
- **Connections** are picked from pictures of what is made; JT gives the last one again, and one
  step gives it to every meeting alike.
- Large models: a change costs what it touches, not what the model holds.
- Opening a large project and changing it no longer stop the window while the volumes of the walls
  and floors are worked out.
- Turning, moving and zooming in 3D draw only what shows: bars in closed concrete and what lies
  behind something else are left out. A building with all its reinforcement turns some six times as
  fast. A model that is cut draws only what the cut leaves.

## Library

- Prices per type, comparing types, strength classes and delivery properties, pile types with their
  symbol, and house styles as files of their own.
- Hatches follow a chosen drawing standard, and a material can have lines of its own. A house style
  has its pens, texts, dimensions, title block and hatches, shown on a sample sheet.
- A strength class says where its values come from, and that they were not checked in the standard.
- At LOD 200 a member is the box it fits in; what fixes the parts is drawn at LOD 500 alone.
- The connectors of the catalogue are types of the library, and the Dutch library has rafters,
  purlins, battens and studs.

## Viewer and Validator

- The sun with its shadows by place, day and time.
- One tree of the elements of every open model; groups, systems and zones of an IFC file.
- A file written again since it was opened is read again in its place with one press.
- Issues sort, group and go as one BCF file; they can also be saved in the IFCX file of their model.
- Rules take regular expressions; clashes measure room to work and show their shortest distance; a
  takeoff has a column per value. After a change of a model a clash run tests only the elements that
  changed.
- Opening a large file, a check or a clash run asks first whether the memory is there.
- Point clouds take the colours of photos.

## Files

- An IFCX file of another program is saved without losing what that program wrote in it.
- IFC: properties, classification and zones are read; services, ports and systems are written.
- Drawings of lines and arcs (DXF, DWG) open as layers, with their fills.

## Without a window, and AI agents

- The suite answers under `/v1` with keys, has a container image, and runs commands from the command
  line.
- The user chooses what an agent may do. An agent can try a list of modelling commands without
  changing anything, press any button by its name and ask for a picture of the project.
- **Everything is a command with one fixed name** (`file.open`, `model.add`, `clash.manage`), every
  button of the window included. `suite-cli` is now the command line every OpenAEC tool has:
  `commands`, `run`, `send`, `connect`, `mcp` and `serve`. An assistant connects itself with the
  sentence under *Connect with AI*, and sees two tools, `suite_command_search` and
  `suite_command_run`. The names commands had before still work in `open-bim-headless`.
  With no folder chosen an assistant now opens from and saves to the folder Documents only; the
  choice is kept in `OpenAEC/suite/agents.json`, so one made before has to be made again.
- The settings say which graphics card draws, and whether a faster one is left unused.
