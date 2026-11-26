# Toile

A desktop studio for fashion pattern drafting and 3D garment simulation, in pure Rust.

Draft patterns from body measurements or import your own SVG/JSON, edit them on a 2D pattern
table, sew edges together, and drape them on a sizable mannequin to test fabric and fit.

![Renders from the built-in renderer](docs/renders.png)

## Download

Get the latest version from the **[Releases page](https://github.com/gouc0505-cloud/Toile/releases/latest)**,
no Rust needed:

- **Windows:** `Toile-windows-x64.zip`. Unzip it and double-click `Toile.exe`. Windows may show a SmartScreen
  warning the first time because the app isn't code-signed: click *More info › Run anyway*.
- **macOS (Apple Silicon):** `Toile-macos-arm64.zip`. Unzip it and move `Toile.app` to Applications. The app isn't
  notarized, so the first time, right-click it and choose *Open* (or allow it in *System Settings › Privacy &
  Security › Open Anyway*).
- **Linux (x64):** `Toile-linux-x64.tar.gz`. Extract it and run `./toile`.

## Run from source

On Windows, double-click **run.bat**. On macOS double-click **run.command**, on Linux run `./run.sh`.
They all do the same as:

```sh
cargo run --release -p toile-app
```

Requires a recent stable Rust (1.80+). On Linux, eframe needs a few system packages, e.g. on Debian/Ubuntu:

```sh
sudo apt install libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev libgl1-mesa-dev
```

Always use `--release`: the solver and renderer are many times slower in debug builds.


**A standalone Toile.exe (Windows):** double-click `build.bat`. It builds a release version and puts `Toile.exe`
in the `dist` folder (and opens it). That file runs on its own, with no Rust needed, so you can copy it anywhere
or share it. Run `build.bat` again after updating the code to rebuild it.

## Workspace

| Crate | What it is | Dependencies |
|---|---|---|
| `toile-core` | Geometry, avatar, drafting, meshing, cloth solver, threaded sim runner, software renderer, SVG/JSON/OBJ/PNG I/O | **none** (std only) |
| `toile-app` | The desktop UI (egui/eframe 0.29): controls, 2D pattern table, 3D fitting stage | `eframe`, `rfd` (file dialogs), `image` (reference pictures) |

Everything that can be tested headlessly lives in `toile-core`:

```sh
cargo test --release -p toile-core          # unit + workflow tests (threaded runner, SVG import → sew → drape)
cargo run --release -p toile-core --example bench
cargo run --release -p toile-core --example drape -- --garment dress --fabric 3 --out dress.png --obj dress.obj
cargo run --release -p toile-core --example drawn -- drawn.png   # pen-drawn half-pattern skirt, mirrored, sewn and draped
cargo run --release -p toile-core --example poses -- out_dir    # a dress draped on every preset pose
cargo run --release -p toile-core --example catwalk -- out_dir 30  # 30 s of the Catwalk as PNG frames (live cloth)
cargo run --release -p toile-core --example cover -- out_dir shirt 0   # the cover shoot: one studio photo per pose
cargo run --release -p toile-core --example pdf -- pattern.pdf Letter imperial   # tiled PDF in inches
cargo run --release -p toile-core --example clipcheck -- jeans 1 8   # how much cloth ends up inside the walking legs
cargo run --release -p toile-core --example patsvg -- tshirt out.svg length=10 width=6   # a garment, its variables changed
```

`drape` options: `--garment tee|dress|skirt`, `--fabric 0..5`, `--size XS|S|M|L|XL`,
`--draft-size` (draft for one size, wear on another), `--view fabric|stretch|mesh`, `--seconds`, `--w --h --ss`, `--theta`.

## Using the app

While something is selected on the table, the constraint marks of everything else are hidden.

### Wardrobe

Toile opens on the **wardrobe**: every garment it can draft, in Tops, Dresses and Bottoms, each
with a sketch and its number of pieces. Click one to start a project with it, drafted for the body
chosen at the top (sizes XS–XL, or *Custom measurements…*; remembered between runs). **Blank
table** starts with nothing on the table (the Draw tool is ready), **Open a project** opens a
`.toile` file, and your four most recent projects are one click away. **New** (Ctrl+N) brings you
back to the wardrobe. In the editor, **Add garment** (top bar) opens the wardrobe as a pop-up: pick
one or several garments and add them below what's already on the table, in one undo step.


**Look.** The Toile mark (a T-shirt pattern piece shaped like a T) is in the top bar and is the window's app icon.
Every tool, tab and action has a line-drawn icon in the same style, drawn as vectors, so nothing depends on font symbols.

**Projects.** *New*, *Open*, *Save* and *Save as* sit in the top bar (Ctrl/Cmd+N, O, S, Shift+S). A project file
(`.toile`) holds everything: pieces, seams, constraints, construction lines, the print layout, per-piece surfaces, the
body and pose, the fabric, the simulation mesh and the units. The window title shows the project name, with a dot
while there are unsaved changes; *New* asks whether to save them first (Save, Don't save or Cancel). *Open* also reads plain pattern JSON and
SVG files, and you can drop a `.toile` file onto the window.

**Units.** The *cm | in* switch in the top bar changes every length in the app (table grid and readouts, sliders,
measurements, variables, PDF) between centimetres and inches. Inches are shown as fractions to the nearest 1/16"; you
can type `12 3/8` into any length field. The choice is remembered between runs.

**Body tab.** Pick a size block (XS–XL) or set height, bust, waist, hip and shoulder width. Under *Pose*, pick a preset
(A-pose, T-pose, Relaxed, Walking, Wide stance, Elbows bent, Arms down) or fine-tune arm angle, elbow bend, leg spread
and walking stride. Any body or pose change re-drapes the garment automatically (even with Auto-drape off). The pattern
keeps its size when the body changes, except dimensions whose formulas use a body measurement (see Variables).

**Garments.** Start from the wardrobe, or add more with *Add garment* in the top bar. The garments:

| Tops | Dresses | Bottoms |
|---|---|---|
| **T-shirt**: set-in sleeves with caps sized to the armholes, neckband | **Slip dress** | **A-line skirt** |
| **Tank top**: scooped neck, narrow straps, deep armholes | **Wrap dress** (wrap-look): two crossover bodice fronts sewn into a waist seam, A-line skirt; **Medical gown**: a roomy knee-length front in one piece, two back panels open down the centre back (overlapping a little), long set-in sleeves with rib cuffs, a bound crew neck | **Pencil skirt**: waist darts front and back, a slight taper, waistband |
| **Kimono tee**: sleeves cut in one with the body | | **Circle skirt**: a full circle in front and back halves, waistband |
| **Raglan tee**: raglan seams from neck to underarm | | **Jeans**: J-shaped front crotch, higher back rise, waistband |
| **Hoodie**: dropped shoulders, long sleeves, rib cuffs and hem band, a two-piece hood | | **Chinos**: higher rise, back darts, straight wide leg |
| **Shirt**: buttoned front (sewn closed at the centre), long sleeves with cuffs, stand collar, shirt-tail hem | | **Shorts**: mid-thigh |
| **Blazer**: shaped centre-back seam, two-piece sleeves, lapels and collar (unlined) | | **Leggings**: negative ease, elastic waistband (drape them in a stretchy fabric) |

**Hats:** a **Beanie** (six gores fitted to the head, with a cuff), a **Bucket hat** (six gores and a two-piece
brim sloping down all round) and an **Ear hood** (a snug hood that frames the face, with two little rounded ears; the
ears are tied to the hood around them, like stuffing, so they stand up). Hats are meshed finer than the rest
(at most 2 cm), since they're small and close-fitting.

Left and right pieces (sleeves, trouser legs, fronts, lapels, hood halves) come as mirrored pairs.

**Variables** (Pattern tab). Every garment brings its own variables, grouped under its name: *Length* (from the high
shoulder point, or the waist, to the hem), *Width* (across the chest at the underarms) and *Sleeve* (cap to hem), as they
apply (a circle skirt has none: its hem is an arc). Each drives dimensions on the garment's pieces, shown on the table
like any dimension with its formula (`tshirt.length = 59.2 cm`). Move a variable's slider and only those dimensions
change: the piece lengthens or widens beyond the dimension's far end (the hem moves down, the side seams move out on
both sides of a symmetric piece), and everything else you've drawn stays. Two garments never share variables: a second
T-shirt gets its own `tshirt2.length`. *New variable* adds your own (double-click its name to rename it; formulas follow).
While you slide one, the pieces it changes are outlined on the body in the fitting view, and the garment re-drapes when
you stop. Let go of a slider at the end of its range and the range grows, so you can keep going.
- **Formulas:** in any dimension's value box, type a value, a variable or a simple formula, Fusion-style:
  `length`, `length + 2`, `tshirt.width / 2`, `hip * 0.25`, `(bust - waist) / 4`. The body measurements `height`, `bust`,
  `waist`, `hip` and `shoulder` work too. A bare number added to a length is in the units you typed it in (it's saved
  as `+ 2 in` when you work in inches); a number that multiplies or divides is a plain factor. Units can be written:
  `5 mm`, `1 in`, `2"`. The dimension then follows its formula whenever a variable or the body changes. As you type,
  the box lists the variables that match (all of them when it's empty or holds a number), with their values: ↑ ↓ pick
  one, Tab (or Enter on a half-typed name) completes it, or click it.

**Reference images** (Pattern tab, or *Add image* in the table toolbar). Import photos or scans of patterns (PNG,
JPEG, WebP, BMP, GIF) to trace over, as many as you like. They show only on the table, under the pieces, each with its
own opacity, and are embedded in the `.toile` file. Click a picture on the table to select it (pieces on top of it still
get their clicks): drag it to move it, drag a corner to resize it (proportions kept), drag the round handle to turn it
(Shift: 15° steps); Delete removes it, Esc or a click elsewhere lets go. *Calibrate scale*: click two points on the
picture whose real distance you know (a ruler, a grid square, a marked length), holding Shift to keep the line level,
upright or at 45°, then type the distance: the picture scales to true size about the first point. A **locked** picture
can't be clicked on the table at all (unlock it in the list); the checkbox shows or hides one.

**Files.** Open/save files by path, drop `.svg`/`.json` files onto the window, or load the sample SVG.
Double-click a piece on the table (or select it in the list) to rename it; right-click an edge › *Rename edge…* (or
select it and press F2) to rename an edge; switch front/back, adjust its placement on the body, curve/straighten the selected edge,
delete a point, duplicate it as the opposite side, or delete it. The inspector also has:
- **Symmetry:** *Mirror left half →* or *← Mirror right half* rebuilds the piece as an exact mirror image of one half
  (about the vertical line through its middle). Use it after edits broke a symmetric piece. Seams and constraints on the
  kept half stay; ones on the replaced half are removed (the toast says how many).
- **Own surface:** give the piece its own print, colour and sheen (a contrast yoke, a check pocket). The physics still
  come from the Fabric tab.

The seams list shows each seam's two edge lengths; a **Δ** flags edges of different lengths. Click a seam in the list
(or a sewn edge on the table) and press Delete to unpick it, or use its ×. The **Constraints** list shows every
constraint with its current value; select one and press Delete, or use its ×.

**Pattern table.** Row 1 holds the title and the *Table | Sheets* switch; row 2 holds the current workspace's tools.
- *Edit* (V): drag corner squares and curve handles; drag a piece to move it on the table; double-click an edge to add a
  point. Symmetric pieces stay symmetric: edits are mirrored, and points on the middle line slide along it.
  Shift snaps to the coarse step (5 mm or 1/4").
  - **Curves on any edge:** select an edge and press C (or *Curve edge*) to curve it, again to straighten it. Alt-drag
    any edge to bend it directly: the curve follows the pointer. Curved edges keep a round handle for fine shaping.
  - **Right-click** an edge, point or piece for a menu: curve/straighten, add a point here, equal length to…, right
    angle to…, unpick seam, delete point, make symmetric, duplicate, delete piece.
  - **Box select:** left-drag on empty table to select every piece the box touches (Shift adds to the selection;
    Shift-click toggles one piece; Ctrl/Cmd+A selects all). Dragging any selected piece moves the whole selection.
  - **Resize handles:** the selection gets eight square handles. Drag a corner to scale width and height, an edge
    handle to scale one direction; Shift keeps proportions. The footer shows the new size and percent.
  - **Delete** removes, in order: the selected constraint, else seam, else point, else the selected pieces.
- **Constraints** (like Fusion 360's sketch constraints; they stay on and re-solve as you edit). The floating
  *Constraints* menu in the table's top-right corner holds the tools; click its header to fold it away (like a
  Blender panel; the shortcuts still work and the active tool shows in the folded header). Each is one-shot: pick it, click two edges,
  the constraint is applied and the table returns to Edit; click it again to add another. Esc cancels.
  - *Equal length* (E): click the edge whose length to keep, then the edge that should match it. Works across pieces,
    e.g. to make two seam edges the same length.
  - *Right angle* (L): click an edge, then another edge of the same piece; the second turns to 90°. Adjacent edges
    give a square corner; the corner they share stays put.
  - *Parallel* (P): click a straight edge, then another straight edge (any piece); the second turns parallel to the
    first and keeps its length. Curved edges are refused (straighten them first), as are neighbouring edges.
  - *Dimension* (K), like Fusion 360:
    - click an edge or construction line, then click empty space: its exact length (curved edges measure along the
      curve);
    - click a line, then a point (or a point, then a line): the point's distance from that line, measured square to
      it;
    - click two points, then move the mouse: above or below them gives the horizontal distance, beside them the
      vertical distance, anywhere else the straight (aligned) distance; click to place it.
    Points are corners, line ends, or the **midpoint** of any edge or line: it snaps when you get close and shows a
    small triangle. A value box opens where you place the dimension; the value then shows as a red label (it shrinks and fades as you zoom out, dropping its formula; double-click
    to change it). Values are typed in the current units (`12 3/8` works).
  - *Midpoint* (J), like Fusion 360's: click a line or edge, then another line or edge: the first one slides so its
    middle sits on the middle of the second. It moves whole, together with any piece it's glued to (an edge moves its
    piece), so nothing gets bent out of shape; move the second line (or its piece) later and the first follows. Or
    click a point, then a line: the point goes to the line's middle. Clicking anywhere on a line picks it; you don't
    have to hit its middle. It's marked by one red triangle icon.
  - Already have an edge or line selected? Picking a constraint uses it as the first pick (Horizontal and Vertical
    apply straight away); a selected point is the first pick for Midpoint and Dimension.
  - *Angle* (A): click two edges or lines, then type the angle in degrees. Edges that meet measure the angle inside
    the corner they share (up to 180°); lines that don't meet take the acute angle between them (up to 90°). The first
    pick stays; the second turns. The value shows on an arc; double-click it to change it.
  - Each constraint is marked by a small icon on both edges. While you drag a point or curve, the dragged geometry
    stays where you put it and the rest follows. A drag can't break a constraint: a dimensioned edge keeps its length
    (drag one end and the other follows round; bend it and its ends give way), and a move that can't keep the
    constraints slides along the one direction that can, or holds still. Click a marker to select it; Delete removes it. If constraints
    fight each other, a toast says by how much.
- **Copy / paste:** Ctrl/Cmd+C copies the selected pieces (one, Shift-clicked or box-selected) with any seams and
  constraints between them; Ctrl/Cmd+V pastes them as new "(copy)" pieces, offset on the table, as often as you like.
  The copy also goes on the system clipboard as Toile JSON.
- **Undo / redo:** Ctrl/Cmd+Z undoes any pattern or body change (drafts, imports, drawing, sewing, unpicking,
  constraints, symmetry, surfaces, moving, resizing, point edits, sheet layout); Ctrl/Cmd+Shift+Z or Ctrl+Y redoes.
- *Construction*: turn on *Construction* in the Draw row (or press G) to draw guides instead of pieces, like Fusion
  360's construction linetype. A rectangle, a circle, or a pen outline drawn with *Fold* on (it closes when you click
  back on the fold, and is mirrored) becomes one solid **guide shape**: dashed amber, listed as GUIDE, it selects,
  moves, resizes and takes constraints as one part like a piece, but is never cut, printed, sewn or simulated.
  *Cut a hole* is greyed out while Construction is on. With the pen, click a start point, then an end point; the
  tool keeps chaining from the last end until Esc, a right-click or a double-click. Points snap to the corners of any
  piece and to other lines' ends (Shift: 45° steps, Alt: place freely). An end placed on a corner stays glued to it:
  move the corner and the line follows; drag the glued end and the corner moves. Lines take the same constraints as
  edges (equal, right angle, parallel, dimension). In Edit, click a line to select it (Delete removes it) and drag a
  free end to move it; drop it on a corner to glue it. Lines are dashed amber and are never printed or simulated.
- *Measure* (M): click two points (corners and line ends snap). The table shows the distance, the angle and the
  horizontal/vertical runs; it stays until you measure again or press Esc. Or click an edge or a construction line
  (anywhere but its ends): its length, along the curve for a curved one (with the straight distance across too).
- *Sew* (S): click an edge, then the edge it joins. Esc cancels.
- *Draw* (D): draw a new piece. While you draw, the Fitting view shows the outline on the body, where the drape will
  place it (front, top at shoulder height), with its size, so you can judge proportions before you finish.
  - **Pen:** click to place corners; press and drag to curve the edge arriving at that point. Click the first point or
    press Enter to close. Backspace removes the last point, Esc cancels. Points snap to the grid (5 mm or 1/8"; hold
    Alt to place freely); Shift locks the segment to 45° steps. A live readout shows segment length and angle.
  - **Fold:** with *Fold* ticked, your first click sets the centre fold. Draw half the piece and click back on the fold
    line (or press Enter) to finish: the half is mirrored into a full, symmetric piece.
  - **Rectangle:** drag from corner to corner, for waistbands, cuffs, pockets and straight panels.
  - **Circle:** drag from the centre out (eight curved edges, true to a circle within 0.1%).
  - **Cut a hole:** with it on, what you draw (pen, rectangle or circle) is cut out of the piece it's drawn on instead
    of becoming a new piece: a neck hole, a cut-out, a keyhole. It may run off the piece's edge to cut a notch or
    scoop (only its part on the piece is cut; the outline and seam allowance stop where it begins), but it has to
    cover some of the piece, can't take most of it, and must miss the piece's other holes. With the Edit tool, select the piece and drag a hole's points to reshape it,
    drag inside the hole to move it; click inside a hole to select it, then Delete (or right-click › *Delete hole*).
    Holes drape as openings, print with their stitching line and a cutting line inside it (the allowance turns in),
    are saved with the project and follow mirrored pairs and resizing.
  - Outlines that cross themselves, or are smaller than 20 cm², are refused with an explanation.
- Scroll to zoom, right-drag to pan. The dashed outline is the seam allowance, set in the Pattern panel's *Seam allowance* section (or on the Sheets row).

**On the table**, each piece is filled with its own surface colour (or the fabric's). A piece that is left-right
symmetric shows its mirror axis as a pale dotted line with a symmetry symbol in the middle; drag one side out of true
and the axis disappears, *Mirror left/right half* brings it back.

**Catwalk** (the third workspace, after *Table* and *Sheets*). Just for fun: the model walks the current garment up
and down a runway in an endless loop, poses for the photographers' pit at the end, turns and walks back. The cloth is
simulated live on the walking body, so skirts swing. The simulation moves the model itself, one pose per step, and
sweeps the limbs from pose to pose over its substeps, so a moving leg pushes the cloth along instead of passing
through it, and what you see is always the pose the cloth was simulated on. It is filmed by a camera operator sitting in the audience with a
hand-held camera: the seat stays put (the operator changes seats between shots, from the front row to high up at
the back), the camera pans to follow the model, zooms with the lens (wide shots, slow push-ins, crash zooms to the
face, garment close-ups) and shakes a little, with the heads of the crowd in the foreground. During the pose it
films from the side so the photographers' flash storm goes off behind her. There's a seated audience of several hundred and plenty
of camera flashes. *Pause*, *Slow-mo / 1× / Fast* and *From the top* are on the toolbar. While the Catwalk runs the
Fitting view holds still; leaving re-drapes the garment in the fitting pose.

**Cover shoot** (the Catwalk's second mode: *Runway | Cover shoot*). The model poses in a photo studio, on a
deep green paper cove, moving through eight poses on a loop (a power stance, mid-stride, bent over at the hips,
seated on a stool, arms out, a close-up, perched on the stool's edge, a look back over the shoulder) while the
camera swings round, pushes in and the flash fires; the garment is simulated live on her. The shot is laid out as the
cover of *TOILE*, the pattern & drape magazine, set in Instrument Serif and Instrument Sans: the masthead sits behind
the model, as on a real cover, with small cover lines about your garment (its name, the size it's cut for, the
fabric, how many pieces), the issue's headline, date and a small barcode. *Freeze cover* keeps the
current shot on the cover; *Export cover…* saves it as a PNG.

**Sheets** (the print layout, like Pepakura's unfold view). Row 2 holds the print options: the *Page setup* menu (paper:
Letter, Legal, Tabloid, A4, A3; portrait/landscape; printer margin; seam allowance, i.e. the cutting line), then
*Auto-arrange*, *Rotate 90°*, *Remove*, *Restore all* and *Fit*. *Export PDF…* (row 1) opens your system's save dialog; the folder
is remembered between runs.
- Drag pieces (or a box selection) between sheets. Select pieces and drag one of the **round corner handles** to rotate
  them freely (Shift: 15° steps; it clicks onto quarter turns). R or double-click turns a quarter.
- **Remove from print** (or Delete) leaves pieces off the PDF without touching the pattern. If a removed piece has the
  same outline as a printed one, or its mirror image (left/right halves, two identical sleeves), the printed piece is
  marked *CUT 2 · also cut … (flip the pattern over)*, its edges carry both pieces' seam numbers (e.g. 3/7), and the
  cover page says how to cut it. *Restore all* puts every removed piece back where it was.
- The PDF starts with a cover page (assembly map, a 5 cm or 2" test square, removed pieces, the seam list), then one page
  per sheet that has pattern on it. Each sheet is labelled (A1, B1, ...) with its neighbours on every edge, and every
  sewn edge carries its seam number so matching numbers are sewn together.

**Fitting.** Pieces wrap around the body, the seams close and are welded, then gravity takes over. Untick
*Auto-drape* to stop the simulation restarting after every pattern edit: make your changes, then press *Re-drape*
(Ctrl+R), which lights up and shows "Pattern changed" while the drape is out of date. Once the drape settles the
simulation idles and the window stops redrawing, so an idle app uses almost no CPU.
Drag the fabric to pull it, drag empty space to orbit, right-drag (or Shift-drag) to pan, scroll to zoom, double-click to
reframe. *Front*, *Side* and *Top* look straight at the model from the front, the side or above. *Stretch* shows a
strain heat map; *Mesh* shows the simulation mesh. *Export OBJ* writes the draped garment (UVs are pattern coordinates in cm).

**Fabric tab.** Thirteen presets: calico muslin, cotton jersey, poplin, silk charmeuse, washed linen, 12 oz denim;
more fluid ones (silk chiffon, rayon challis, rib knit) and stiffer ones (neoprene scuba, cotton canvas, wool felt,
faux leather: bending stiffness goes up to 130, past any woven). Six
surface prints, base colour, sheen, and the physical properties: weight (g/m²), stretch, bending stiffness, friction.
*Simulation mesh* trades smoothness for speed (3.2 / 2.5 / 1.9 cm particle spacing).

### Sleeves

Each piece has a **Wraps around** setting in the inspector: *Torso*, *Left arm*, *Right arm*, *Left leg*, *Right leg*, *Head* (hoods: the x = 0 edge is the face opening), *Hat crown* (the bottom edge goes round the head at the placement height, the piece runs up over the top; the placement offset turns it round the head) or *Hat brim* (part of a flat ring round the piece's origin, spreading out from the head). **Starts on top by** lifts a piece that overlaps another (a wrap front, a lapel) a little outside it before draping, so the layers start in the right order. Trouser pieces wrap the torso above the crotch and their leg below it (front pieces over the front of the leg, back pieces over the back). A
sleeve wraps around its arm before draping: its centre line runs along the top of the arm and its
highest point (the cap) sits at the shoulder. Pieces are laid outside-up, so a left and a right
sleeve are mirror images: on the left arm the half with x > 0 goes to the front, on the right arm
to the back. Sew the cap
halves to the front and back armholes and the two underarm edges to each other. When the pose has
the arms down, the garment is put on with the arms raised and the arms then ease down into the pose,
the way you'd get dressed.

### Symmetry

A piece can keep a **left–right** and/or a **top–bottom** symmetry (constraints respect it too: a constraint on one side is mirrored onto the other) (drafted pieces and pieces drawn
on a fold start left–right symmetric; *Mirror left/right/top/bottom half* in the inspector or the
right-click menu make one). While it's kept, every edit is mirrored: points, edges, curves, added
and deleted points. A point or edge that sits on the middle line (a centre-front neck point, a hem
that crosses the middle) only slides along that line, so the symmetry can't break by accident.
**Break** in the inspector lets you edit the halves freely; the piece then stays asymmetric (no mirror axis shown)
until you make it symmetric again.

### Left / right pairs

Pieces that are mirror images of each other (like the T-shirt's two sleeves) can be **paired**:
edit the shape of one (move a point, bend an edge, add or delete a point, resize, make symmetric)
and the other follows, mirrored. Placement on the body follows too, mirrored. Each keeps its own name, position on the table and surface. Select
a piece you drew and use **Duplicate as left** / **Duplicate as right** (inspector or right-click)
to make its mirrored, paired twin; if it wraps an arm, the twin takes the other arm. A dashed link
shows the pair when one is selected; **Unpair** lets you make them different on purpose.

### Front and back

Every piece lies on the table **outside up**, the way you'd lay it on the fabric: a front piece as
seen from the front, a back piece as seen from behind. So a back piece is the mirror image of the
front piece it matches (the jeans' back left is drawn crotch-side left, its front crotch-side
right). Back pieces are drawn darker and hatched. **Duplicate as back** (or *as front*) adds that
mirror image and pairs the two, so editing one edits the other, mirrored (a piece already in a
left/right pair is copied without pairing). Projects saved by earlier versions, which drew back
pieces as seen from the front, are turned the new way when opened.

### Keyboard shortcuts (Table)

| Key | Tool | | Key | Constraint |
|---|---|---|---|---|
| V | Edit | | E | Equal length |
| S | Sew | | L | Right angle |
| D | Draw | | P | Parallel |
| G | Construction lines | | H | Horizontal |
| M | Measure | | I | Vertical |
| | | | K | Dimension |

In Edit: drag a point or an edge to move it, drag inside a piece to move the piece.
Shift-click points or edges to pick several points (on any pieces) and drag them together;
Alt-drag a box to pick every point inside it. Delete removes the picked points.

## How the simulation works

- **Solver:** small-step XPBD (14 substeps × 60 Hz), two stretch iterations per substep, distance-based bending,
  velocity clamping, contact friction. Fabric presets map to mass per area and to stretch/bend compliance.
- **Seams:** pieces are placed around the body with an arc-length-preserving wrap, pulled together by shrinking
  zero-length constraints, and then **welded**: paired particles merge into one, triangles from both pieces share those
  vertices, and bending constraints span the seam (with rest lengths from unfolding both triangles flat). This is what
  keeps seams smooth instead of forming ridges. Back pieces are wound so every face points away from the body, so
  normals agree across seams.
- **Collision:** the torso is an implicit lofted surface (pushes along its gradient, so sloped areas like hips and
  shoulders carry weight), limbs and head are tapered capsules with bounding-box rejection; self-collision uses a
  preallocated spatial hash between different pieces.
- **Threading:** the solver runs on its own thread at a real-time 60 Hz pace and publishes snapshots; the UI never
  waits on it. The renderer is a deferred, banded multi-threaded rasteriser with a key-light shadow map and per-pixel
  procedural prints; it renders at logical resolution while things move and refines at full resolution once still.

## File formats

- **Pattern JSON** (`toile-pattern`, v1): pieces with `corners`, `ctrls` (quadratic Bézier control per edge or `null`),
  `edgeNames`, `side`, `layout` (table position) and `place` (body offset), plus `seams`, `constraints` (a dimension
  driven by a formula carries `formula`, and `stretch` for a garment's own), `variables` and the `body` measurements.
  A project (`.toile`) adds the fabric, units and mesh spacing, and the reference image (`reference`: placement,
  opacity and the original image file, base64).
  Files saved by the earlier web version of Toile open as-is.
- **SVG import:** `path` (all commands incl. arcs), `polygon`, `polyline`, `rect`, `circle`, `ellipse`, with `transform`s
  and nested groups. Units come from the root `width` + `viewBox` (mm, cm, in, pt, px). Corners are detected and smooth
  runs are fitted with quadratic curves. Element ids containing "front"/"back" set the side.
- **OBJ export:** welded garment mesh with normals and pattern UVs, one group per piece.

## Releases

Downloads are built by GitHub Actions (`.github/workflows/release.yml`) for Windows, macOS and Linux. To publish a
new version, raise `version` under `[workspace.package]` in `Cargo.toml`, update `.github/release-notes.md`, and push
to `main`: when that version has no release yet, the workflow builds the three downloads and publishes release
`vX.Y.Z` with them. (Pushing a `vX.Y.Z` tag, or running the workflow from the Actions tab, works too.) Every push to
`main` also runs the `toile-core` tests (`.github/workflows/ci.yml`).

## License

Toile is released under the [MIT License](LICENSE). The bundled Instrument Serif and Instrument Sans fonts
(`crates/toile-app/assets/fonts`) are under the SIL Open Font License; their licenses are next to them.
