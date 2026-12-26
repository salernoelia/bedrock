// The notes shown in the website's screenshots.
import type { Demo } from "../../src/dev/mock";

const cabin = `---
tags:
  - cabin
  - build/2027
status: Foundations in April
---
A single room, a wood stove and one long window facing the water. Budget in [[Cabin budget]], timber from [[Sawmill visit]].

## Before the ground thaws

- [x] Survey the slope
- [x] Permit from the municipality
- [ ] Order larch for the cladding
- [ ] Book the excavator for week 14

## Materials

| Part | Wood | Amount |
| --- | --- | ---: |
| Frame | Spruce, C24 | 3.2 m³ |
| Cladding | Larch, untreated | 58 m² |
| Deck | Oak | 14 m² |

## The window

> One opening, as wide as the table, low enough to see the lake while sitting.

Sill at 62 cm. Triple glazing, fixed pane, the stove on the opposite wall. #cabin
`;

export const demo: Demo = {
  name: "Notebook",
  // The dates after links are a preference; without them the text reads cleaner.
  linkDates: false,
  folders: ["Cabin", "Daily", "Journal", "Recipes", "Templates"],
  files: {
    "Cabin/Cabin by the lake.md": cabin,
    "Cabin/Cabin budget.md": "# Cabin budget\n\nTimber, window and stove for [[Cabin by the lake]].\n",
    "Cabin/Sawmill visit.md": "# Sawmill visit\n\nLarch is dry by March. They cut the frame to length.\n",
    "Cabin/Stove options.md": "# Stove options\n\nSoapstone holds heat overnight. Ask about the window side.\n",
    "Journal/First frost.md": "# First frost\n\nThe lake steamed until ten. Measured the window again.\n",
    "Journal/Walking the ridge.md": "# Walking the ridge\n\nFound the old larch stand above the path.\n",
    "Recipes/Rye bread.md": "# Rye bread\n\nStart the sour the evening before.\n",
    "Reading list.md": "# Reading list\n\n- [ ] A Pattern Language\n- [x] In Praise of Shadows\n",
    "Daily/2026-12-25.md": "Quiet day.\n",
    "Daily/2026-12-26.md": "Sketched the window wall for [[Cabin by the lake]].\n",
    "Templates/Daily.md": "# {{date}}\n",
  },
  tags: [
    { name: "cabin", count: 9 },
    { name: "build/2027", count: 4 },
    { name: "journal", count: 21 },
    { name: "recipes", count: 7 },
    { name: "reading", count: 3 },
  ],
  backlinks: [
    { source: "Cabin/Cabin budget.md", line: 3, context: "Timber, window and stove for [[Cabin by the lake]]." },
    {
      source: "Daily/2026-12-26.md",
      line: 1,
      context: "Sketched the window wall for [[Cabin by the lake]].",
    },
  ],
  tasks: [
    ["Send the drawings to the municipality", -1],
    ["Order larch for the cladding", 0],
    ["Call the sawmill about delivery", 0],
    ["Book the excavator", 4],
    ["Compare stove quotes", 9],
  ],
  events: [
    [0, 9, "Site walk with Noor", "North slope"],
    [0, 14, "Sawmill", "Steg"],
    [1, 11, "Window maker"],
    [3, 18, "Dinner at the lake"],
  ],
};
