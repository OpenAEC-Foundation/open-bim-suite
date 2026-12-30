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
| Temperature asked for, heated or not | said of the room | there |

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

The suite does not work out the heat loss. It hands over an energy model of the rooms, and Open Heatloss
Studio does the sum. The model is an IFCX file (*File > Export the energy model*, or the command
`energy.model`), which that program opens as a project (`crates/suite-modeller/src/energy.rs`).

What is in it, per room: its net area, height and volume, whether it is heated, the temperature asked for,
the air it needs, and every surface that closes it in, once:

| Data | Where it is from |
|---|---|
| What is behind it | The outside air, the ground, another room, or a room that is not heated. The ground counts once the project says how high it lies (*Levels*). |
| Area | Measured inside the room, along its slope, without the openings in it. A door or a window is a surface of its own. |
| The way it looks and how steep it is | Its normal, turned to true north |
| Transmittance (U) | `ThermalTransmittance` in a property set of its type. Otherwise 1 / (Rsi + R + Rse): R is its layers together, with the surface resistances of ISO 6946. |
| Solar transmittance (g) of a window | `SolarHeatGainTransmittance` in a property set of its type |

Choices made:

- **Between two rooms** both surfaces count as level (0.13 m²K/W each). A floor then has one U-value,
  the same from above and from below.
- **A cavity** counts as an air layer that is not ventilated (ISO 6946, table 8), unless its material says
  how it conducts. The file says so.
- **A frame** is worked out by the combined method of ISO 6946: the mean of an upper and a lower limit. How
  much of it is timber is counted from the studs, plates and headers the system is made of. Where the two
  limits lie more than a factor 1.5 apart, or steel leads through the insulation, that method does not
  hold: the U-value has to be said on the type, as for a curtain wall.
- **Behind cladding on battens and under tiles** the air moves: what lies outside that does not count.
- **Against the ground** the equivalent U-value of ISSO 51 and 53 goes along, from the area and the outer
  girth of the ground floor and its depth. Heatloss Studio counts a floor without it for nothing.
- **A model that lacks something says so.** What is missing is a list in the file and in the answer of the
  command: a material without conductivity, a window without a U-value, a room without a temperature,
  the ground, the north, sides of a room closed by nothing known. A surface without a U-value is written
  with 0 and has that in its name. The name proposed for such a file has *not complete* in it.

Not in it yet:

- two floors laid on each other as elements of their own: the nearest counts;
- losses along the edges of surfaces, and the airtightness of the building.

## Air handling unit

- The sum of the flows, and the loss of the critical way for supply and for extract. There.
- From the maker, per unit of the library: the flow against the pressure, the power, the heat
  recovered, the sizes and the connections. To add to the type.

## Order

1. Surfaces per room, with what is behind them.
2. Use of a room and the table of ventilation needs.
3. The limits of speed and friction with the type of a run, and the report of the pressure loss.
4. The energy model for Open Heatloss Studio. There.
5. Selecting a terminal and an air handling unit, once types carry the figures of their makers.
