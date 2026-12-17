---
name: pliego
description: Draw diagrams (architecture, infrastructure, flows, wireframes) on a pliego board shown next to the terminal. Use when the user asks for a diagram, a drawing or a visual explanation, says "draw it", "on the board" or "in pliego" (in any language), or when a message starts with "[pliego <path>".
---

# pliego

pliego shows a `.pliego` file in a pane next to you and redraws it every time the file changes. You only write text: the user sees the drawing appear.

## Steps

1. `pliego open <file>.pliego` opens it on the right (Rex, cmux or herdr). If it is already open, it does nothing. Run it once per board.
2. Add with `pliego add` and relative positions; do not work out coordinates:
   ```sh
   pliego add auth.pliego <<'EOF'
   box web "Web app" color=blue fill=semi
   box api "API Gateway"
   ellipse db "Postgres" below=api color=green fill=semi
   frame back "Backend" around=api,db
   arrow web -> api "POST /login"
   arrow api -> db "SQL"
   EOF
   ```
   It prints the ids it created. With no position, each shape goes to the right of the previous one.
3. `pliego png <file>` saves an image and prints its path: read it to check your drawing. If the file has an error, it prints the line and exits with code 1.
4. To share: `pliego export <file> out.svg|png|excalidraw`. Bring in a `.excalidraw` with `pliego import a.excalidraw`.

## Format (one line per element)

```
pliego 1 style=draw                     header; style: sketch (default), draw, clean
box|ellipse|diamond|note|frame ID "text" [x y width height]
text ID "text" [x y]
arrow [ID] FROM -> TO "label"           FROM/TO: an id or x,y
line|ink ID x,y x,y …
```

- Position (only in `add`, without coordinates): `right-of=ID`, `left-of=ID`, `below=ID`, `above=ID`; frames: `around=ID,ID`.
- Attributes: `color=` black grey red orange yellow green blue violet or `#rrggbb` · `fill=` none semi solid hachure cross · `dash=` dashed dotted · `size=` s m l xl · `style=` sketch draw clean · `font=` sans mono · `head=` none start both · `text=` text color (without it, the one that reads best on the fill) · `align=` top-left top top-right left right bottom-left bottom bottom-right or `x,y` between 0 and 1 (`align=0.3,0.75`) (without it, centered).
- Ids are letters, numbers, `_ - .`. Default values are not written.

## Rules

- The board belongs to the user: do not move or delete what you did not create, unless they ask.
- To change something that exists, edit its line in the file; to add, use `pliego add`.
- Few elements and short labels: a diagram is understood at a glance.
- One color per layer or role (for example blue for clients, violet for services, green for data).
- A message `[pliego <path> · selection: a, b] request` comes from the board: work on that file and those ids.
