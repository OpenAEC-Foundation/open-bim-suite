# What the calculations of the building services need from the model

A proposal: which data each calculation takes from the model, what is there, and what still has to
be recorded. A figure that the model does not have is asked for or left out. It is never assumed
without saying so.

## Rooms and zones

| Data | Where it is | State |
|---|---|---|
| Outline, area, level | worked out from the walls | there |
| Height, volume | from its floor up to the lowest ceiling, floor or roof over its middle; 2.6 m where nothing lies over it | there; one height for the whole room |
| Name, zone, number of people | said of the room | there |
| Use | said of the room, by the key of a regulation | there for the Netherlands |
| Temperature asked for | — | to add, by use |

## Ventilation

- **Need of a room**: typed as supply and extract (m³/h), or by what the room is for in a new building in
  the Netherlands (`bim_nl::air`, Bbl article 4.122): a dwelling by its area, another building by the
  people it is for, and a room with alcohol by both. The room names the article and the figure it
  used. Other countries: to add, each with its regulation and edition.
- **What there is**: the terminals in the room, their flow and their service. There.
- **Balance**: per room and per zone. There.
- **Choosing by what is asked**: a terminal or a unit selected takes the smallest type of the
  library that can carry its flow and give its pressure ("Smallest type that can carry it"). A type
  that says no highest flow is never chosen.
- **What a type can carry**: a type of the library says the highest flow and, for a unit or a pump, the
  highest pressure, as its maker gives them. A terminal or a unit asked more is said to be looked at. There.
- **Sizing of a terminal**: needs, per size, that flow at a noise level and the throw. To add.

## Flow and size of a run

- The flow of every terminal, the unit, and the runs between them with their connections. There.
- The highest speed and the highest friction (Pa/m) to size by. Both are typed when runs are sized;
  to record them with the service type, by place (main run, branch, connection).

## Pressure loss

- Length, inner size (a lining taken off), roughness of the material, loss factor of each fitting,
  the loss of each part and appliance. There; a factor nobody said is an estimate and is marked so.
- The schedules list the loss on the way to every terminal and in every run, and the critical way.
  There. A schedule stands on a sheet; the report (a PDF) has the input beside it.

## What is cut

A service type of the library has the length it is sold in, to be changed to that of the maker. A run
is cut to length between its fittings (`Model::cut_length`) and is so many whole lengths and a rest;
the cutting list has a row for all pieces of one type, size and length
(`crates/suite-modeller/src/pieces.rs`). Not yet: what goes into the socket of a fitting, taking more
than one piece from a length, and splitting a run on the drawing where two lengths meet.

## Heat loss of a room

| Data | Where it is | State |
|---|---|---|
| Layers of walls, floors and roofs with their conductivity | build-up and material of the library | there where the library has the conductivity |
| Which surfaces close a room in, and what is behind each | worked out from the walls | the areas of its walls and openings, its ceiling and its floor are there, to the outside and to other rooms; the command `model.rooms` gives each wall, floor and roof with its element, what is behind it and how steep it lies. The ground is told apart from the outside air once the project says how high it lies (*Levels*): of the walls what is under it, and a floor no more than 0.5 m over it |
| Windows and doors in those surfaces, with their U-value | openings of the walls; U-value | area there, U-value to add to the type |
| Linear losses at the edges | the joins of the elements | to add to the type of the join |
| Temperature outside, of the ground, of rooms not heated | — | to add to the project's location |
| Air through gaps and by ventilation | room | the ventilation is there, the airtightness is to add to the project |

The model can hand over all of this whichever program does the sum. **To decide**: whether the heat
loss is calculated in this suite or by another OpenAEC program that gets these surfaces. The surfaces
per room are needed either way and come first.

## Air handling unit

- The sum of the flows, and the loss of the critical way for supply and for extract. There.
- From the maker, per unit of the library: the flow against the pressure, the power, the heat
  recovered, the sizes and the connections. To add to the type.

## Order

1. Surfaces per room, with what is behind them.
2. Use of a room and the table of ventilation needs.
3. The limits of speed and friction with the type of a run, and the report of the pressure loss.
4. Heat loss, once it is decided where.
5. Selecting a terminal and an air handling unit, once types carry the figures of their makers.
