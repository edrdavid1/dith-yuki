# Layers window — exact layout handoff

Self-contained rebuild of the **Layers** panel. All sizes in **px**. Border width everywhere: **1.5**. Corner radius: **0**.

Palette used in this window:

| Role | Color |
|---|---|
| Chrome / row cells / footer / controls bg | `#CDCDCD` |
| List well (behind rows) | `#999999` |
| Input / opacity face | `#FFFFFF` |
| Ink | `#000000` |
| Selected name cell | sunken (black top+left, white bottom+right) |
| Accent (drop line, footer hover) | `#8181FF` |
| In-list “add layer” text (idle) | `#CDCDCD` |
| Hidden eye icon | opacity **0.3** on the glyph |

Raised bevel = white top+left + black bottom+right.  
Sunken field = black top+left + white bottom+right.

---

## 1. Full stack (top → bottom)

```text
┌─────────────────────────────────────────────┐  ← outer frame: black 1.5 (omit if host already frames)
│ Titlebar "Layers"                     20    │  ← #CDCDCD, bottom black 1.5 rule
├─────────────────────────────────────────────┤
│ Controls (blend + opacity)            40    │  ← #CDCDCD, pad 0 5, bottom black 1.5
├─────────────────────────────────────────────┤
│                                             │
│ List well #999  (flex grow)                 │  ← pad 3 5, row gap 3
│   [eye 35][ name ………… ][ico 35]  ×N          │  ← each row height 35
│   [eye 35][ Image Source ][ico 35]          │
│   add layer +                          ≥28  │
│                                             │
├─────────────────────────────────────────────┤
│ Footer                                22    │  ← #CDCDCD, top black 1.5; + and trash flush right
└─────────────────────────────────────────────┘
```

| Region | Height | Notes |
|---|---|---|
| Titlebar | **20** fixed | Shared window chrome; title `"Layers"` |
| Controls row | **40** fixed | Blend dropdown left, opacity right |
| List area | **flex: 1** | `min-height: 0`, scroll inside |
| Footer | **22** fixed (`min-height: 22`) | |

Root panel (`.lp`):

- `display: flex; flex-direction: column; height: 100%; overflow: hidden`
- Background of root: **`#999`** (list well shows through; titlebar/controls/footer paint their own gray)
- Outer `border: 1.5 solid #000` when standalone
- **No** outer border when docked in a framed tab host or floating content host (parent draws the frame)
- When floated, hide the nested titlebar (host provides floating chrome)

---

## 2. Titlebar (20)

Same shared titlebar as other panels:

| Spec | Value |
|---|---|
| Height | 20 (min=max=20) |
| Fill | `#CDCDCD` |
| Bottom edge | black 1.5 full width |
| Pad | `0 3`, gap `2` |
| Title | `"Layers"`, 14px, weight 800, black |
| Docked controls | 14×14 squares left + right, ridges flanking title |
| Floating | close / min / zoom on left (when undocked) |

Titlebar strip background behind chrome: `#CDCDCD`.

---

## 3. Controls row (40) — blend + opacity

```text
|← pad 5                                        pad 5 →|
| [ Blend ▾ ………… ]              Opacity : [100%][▾]   |
|   max-width 160                 gap 4               |
|←——————— space-between —————————————————————————————→|
|                    height 40, #CDCDCD                |
|                    bottom border black 1.5           |
```

| Spec | Value |
|---|---|
| Height | **40** |
| Pad | **`0 5`** (horizontal 5, vertical 0) |
| Align | center vertically; `justify-content: space-between` |
| Fill | `#CDCDCD` |
| Bottom border | black 1.5 |

### 3.1 Blend dropdown (left)

Compact dropdown (full behavior in `CONTROLS_DROPDOWN_SLIDER.md`):

| Spec | Value |
|---|---|
| Wrapper | `flex: 1`, `min-width: 0`, **`max-width: 160`** |
| Field height | **20** |
| Face | sunken white + raised 20×20 arrow |
| Options | `Normal`, `Multiply`, `Screen`, `Overlay`, `Darken`, `Lighten`, `ColorDodge`, `ColorBurn`, `HardLight`, `SoftLight`, `Difference`, `Exclusion` |
| Disabled | when nothing selected (no filter and no layer) — opacity **0.5** |

### 3.2 Opacity group (right)

```text
[Opacity :][ sunken text ][ raised ▾ ]
   13px      min 40–max 50   20×20
   ml 4      pad 0 6         arrow 10×10
```

| Part | Spec |
|---|---|
| Group | flex row, `align-items: center`, **`gap: 4`** |
| Label | text **`Opacity :`** (space before colon), font **13**, black, `margin-left: 4`, nowrap |
| Control cluster | inline-flex, height **20**, gap 0, white base, `overflow: visible` |
| Text input | no border; height 100%; **`min-width: 40`**, **`max-width: 50`**; pad **`0 6`**; sunken field bevel; 14px centered; shows e.g. `100%` |
| Arrow button | **20×20**, gray raised bevel, dropdown arrow glyph **10×10** centered |
| Disabled | input + button opacity **0.5** (also when dither locks opacity at 100%) |

#### Opacity popup (when arrow opens)

| Spec | Value |
|---|---|
| Position | absolute; **`top: 24`**, **`right: 0`** (under the control, right-aligned) |
| Width | **160** |
| Padding | **8** all sides |
| Fill | `#CDCDCD` |
| Border | black 1.5 |
| Shadow | hard **`2px 2px 0 rgba(0,0,0,0.2)`** |
| Slider track | full width of content; height **5** (Layers variant); fill `#999`; black 1.5 border |
| Carriage | 16×35; **`top: -11.5`** on this 5px track; same end-pad math as horizontal slider (`END_INSET = 8`) |
| Value domain | 0…100 (percent); maps to opacity 0…1 |

Dismiss popup on outside click. Do not open when opacity is locked.

---

## 4. List area

| Spec | Value |
|---|---|
| Flex | `1 1 auto`, `min-height: 0`, `overflow: hidden` |
| Scroll | vertical only (SimpleBar or equivalent) |
| Scroll gutter | reserve **13** on the right when scrollable (content wrapper pad-right 13) so rows don’t jump |

### List inner (`.lp-layers-list`)

| Spec | Value |
|---|---|
| Display | column flex |
| Gap between rows | **3** |
| Padding | **`3` top/bottom, `5` left/right** |
| Background | `#999999` |

### Stack order (top → bottom in the UI)

1. Effect / filter rows (display order — typically top of stack first as shown in UI)
2. Drop indicator when dragging (see §6)
3. **Image Source** row (always last real layer)
4. In-list **add layer** control (under Image Source)
5. Empty placeholder only if there is no image source and no filters

---

## 5. Layer / effect row (35)

```text
┌──────┬──────────────────────────────┬──────┐
│ eye  │  #3 Dithering                │ ico  │  height 35
│ 35×35│  flex grow, pad 0 10, 18px   │ 35×35│
└──────┴──────────────────────────────┴──────┘
  raised     raised (sunken if selected)  raised
```

| Part | Spec |
|---|---|
| Row height | **35** fixed, flex-shrink 0 |
| Row layout | horizontal flex, `align-items: center` |
| Cursor | pointer; grab while dragging filters |
| Gap between cells | **0** (cells butt against each other) |

### Eye button (left)

| Spec | Value |
|---|---|
| Size | **35 × 35** |
| Fill | `#CDCDCD` |
| Border | none |
| Bevel | **raised** |
| Pad | 0 |
| Icon | open-eye glyph at **18 × 18**, centered |
| Visible | icon opacity **1** |
| Hidden | icon opacity **0.3** (button still raised) |
| Hover | face `#CDCDCD` / hover gray wash (`--bg-hover`) |

Click toggles visibility; **stop propagation** so it doesn’t change selection alone incorrectly.

### Name cell (center)

| Spec | Value |
|---|---|
| Flex | `1` |
| Height | **35** |
| Pad | **`0 10`** |
| Fill | `#CDCDCD` |
| Bevel idle | **raised** |
| Bevel selected | **sunken** (`.lp-layer-row-selected .lp-layer-name`) |
| Font | **18px**, black, weight 800 / UI stroke |
| Text | single line, ellipsis overflow |
| Effect label | `#N Name` (e.g. `#1 Dithering`) |
| Image Source label | exactly `Image Source` |

**Rename (effects only, double-click name):**

| Spec | Value |
|---|---|
| Input height | **30** |
| Width | 100% of name cell |
| Fill | white |
| Border | black 1.5 |
| Pad | **`0 0 0 10`** |
| Font | 18px black |
| Bevel on cell | removed while editing (`box-shadow: none` on input) |

### Type icon cell (right)

| Spec | Value |
|---|---|
| Size | **35 × 35** |
| Fill | `#CDCDCD` |
| Bevel | **raised** |
| Glyph | effect / image icon **18 × 18**, centered, black |

Image Source uses `image.source` icon 18×18. Effects use kind-specific 18×18 icons (dither, curves, glitch, etc.).

### Selection rule

- Selected row: **only the name cell** goes sunken — eye and icon stay raised.
- No blue/lilac fill on the row.

### Dragging

| State | Spec |
|---|---|
| Row being dragged | opacity **0.4–0.5** |
| Drop indicator | height **2**, fill `#8181FF`, full list width, no margin |

---

## 6. In-list “add layer”

Under Image Source:

| Spec | Value |
|---|---|
| Width | 100% |
| Min height | **28** |
| Pad | **`4 10`** |
| Gap (label ↔ plus) | **4** |
| Align | center |
| Background | transparent (no bevel) |
| Text | **`add layer`**, 16px, weight 800, color **`#CDCDCD`** |
| Plus icon | **14 × 14**, currentColor mask |
| Hover | text + icon → **white** |

Empty state (no layers at all): large centered `add layer` at 18px using `#CDCDCD` as fill color text; hover → white.

---

## 7. Footer (22)

```text
┌─────────────────────────────────────────────┐
│                              [+][🗑]        │  height 22
└─────────────────────────────────────────────┘
  #CDCDCD, top black 1.5
  buttons flush right; each 20 wide × full height
```

| Spec | Value |
|---|---|
| Height | **22** (`min-height: 22`) |
| Fill | `#CDCDCD` |
| Top border | black 1.5 |
| Pad | **0** (default) |
| Layout | flex, `justify-content: flex-end`, `align-items: stretch` |
| Right-dock macOS inset | if docked on right, `padding-right: 5` (`--dock-footer-inset`) so buttons clear the rounded outer corner; **0** on Windows |

### Footer buttons

| Spec | Value |
|---|---|
| Width | **20** each |
| Height | 100% of footer (22) |
| Fill | `#CDCDCD` |
| Border / bevel | **none** |
| Icons | plus **14×14**, trash **14×14**, centered, black |
| Hover / active | fill **`#8181FF`**, icon/text **white** |
| Disabled (trash with no effect selected) | opacity **0.4**, not-allowed |
| Order | **Add** then **Delete** (left to right within the right-aligned pair) |

Add = create effect / open chooser. Trash = delete selected **effect** only (disabled when no filter selected).

---

## 8. Measurement cheat sheet

| Element | Size / padding |
|---|---|
| Outer border | 1.5 black (if not host-framed) |
| Titlebar | h 20; pad 0 3; gap 2; controls 14×14 |
| Controls row | h 40; pad **0 5** |
| Blend dropdown | max-w 160; field h 20; arrow 20×20 |
| Opacity label | 13px; ml 4; gap to control 4 |
| Opacity input | h 20; min-w 40; max-w 50; pad 0 6 |
| Opacity arrow | 20×20; glyph 10×10 |
| Opacity popup | w 160; pad 8; top 24; right 0; shadow 2 2 0 @ 20% |
| Opacity track | h 5; carriage top −11.5 |
| List pad | **3** vertical, **5** horizontal |
| List gap | **3** |
| Row | h **35** |
| Eye / icon cells | **35×35**; glyph **18×18** |
| Name pad | **0 10**; font 18 |
| Rename input | h 30; pad left 10 |
| Drop line | h 2; `#8181FF` |
| Add-in-list | min-h 28; pad 4 10; gap 4; font 16; plus 14 |
| Scroll gutter | 13 right |
| Footer | h 22; buttons 20×22; icons 14×14 |
| Right-dock footer inset | 5 (macOS only) |

---

## 9. Behavior summary (UI-relevant)

- Selecting a filter row drives blend/opacity for that filter; selecting Image Source drives layer blend/opacity.
- Dither “Strict/Mixed” may lock opacity at 100% (controls disabled; tooltip explains).
- Filter rows are reorderable by drag; Image Source is not dragged in the same way.
- Double-click effect name to rename; Enter commits, Escape cancels.
- Footer trash only deletes the selected effect.

---

## 10. iced rebuild notes

1. Column: titlebar 20 → controls 40 → scrollable list → footer 22.  
2. List background `#999`; each row three raised cells; selected name → sunken.  
3. Reuse dropdown + slider carriage specs from the controls docs for blend + opacity popup.  
4. Keep the **3 / 5 / 35 / 40 / 22** numbers exact — that is the Figma-matched spacing.  
5. Do not card-wrap rows in extra chrome; the three cells *are* the chrome.
