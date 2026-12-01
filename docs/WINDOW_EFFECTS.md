# Effect settings window — exact layout handoff

Self-contained rebuild of the **Effect** panel. Two modes share the same shell:

1. **Chooser** — “layer selection cards” (pick an effect type when nothing is selected / no filters yet)  
2. **Settings** — parameter editors for the active effect  

All sizes in **px**. Border **1.5**. Radius **0**.

| Role | Color |
|---|---|
| Panel / card / button face | `#CDCDCD` |
| Field face | `#FFFFFF` |
| Ink | `#000000` |
| Section labels / hints muted | `#555555` |
| Hover wash on chooser cells | gray hover (`#CDCDCD` family / `--bg-hover`) |
| Accent | `#8181FF` only if used elsewhere — **not** for chooser selection fill |

Raised = white top+left, black bottom+right.  
Pressed = swap.  
Sunken field = black top+left, white bottom+right on white.

Shared controls: titlebar → `WINDOW_TITLEBAR.md`; dropdowns/sliders → `CONTROLS_DROPDOWN_SLIDER.md`.

---

## 1. Shell (both modes)

```text
┌─────────────────────────────────────────────┐  ← outer black 1.5 if standalone
│ Titlebar 20  ("Effect" or effect name)      │
├─────────────────────────────────────────────┤
│ Scroll body (flex grow)                     │
│   … chooser cards  OR  settings …           │
│   pattern action row (bottom of scroll)     │
└─────────────────────────────────────────────┘
```

| Spec | Value |
|---|---|
| Root | column flex, `height: 100%`, fill `#CDCDCD`, `overflow: hidden` |
| Outer border | black 1.5 when standalone; **none** inside framed tab / floating content host |
| Titlebar | shared 20px chrome; title `"Effect"` in chooser mode; settings mode uses effect name (`Dithering`, `Curves`, `RGB channels`, …) |
| Scroll region | `flex: 1`, `min-height: 0` |
| Scroll gutter | **always** reserve **13** pad-right on content wrapper (even when not scrolling — avoids Curves graph flicker) |

There is **no** 22px Layers-style footer strip. Pattern buttons live **inside** the scroll content at the bottom.

---

# Part A — Chooser cards (effect type picker)

Shown when there is no selected layer with filters (Layers cleared selection / add-effect flow).

## A1. List container

| Spec | Value |
|---|---|
| Class role | `effect-chooser-list` |
| Layout | column flex, **`align-items: center`** |
| Gap between cards | **6** |
| Padding | **`12 0`** (12 top + bottom, **0** left/right) |
| Role | listbox |

Cards are **not** full bleed — each row is inset.

## A2. One card (row)

```text
|← 10px inset (via width calc)              10px →|
┌──────┬──────────────────────────────────────────┐
│ ico  │  Dithering                               │  h 35
│ 35×35│  flex, pad 0 10, font 18                 │
└──────┴──────────────────────────────────────────┘
  raised     raised
```

| Spec | Value |
|---|---|
| Row | button; transparent outer; height **35**; width **`calc(100% - 20px)`** (= **10** inset each side); pad **0**; radius **0**; overflow hidden; cursor pointer |
| Gap between icon + label cells | **0** (flush) |
| No selected fill | chooser options are not “selected” in the Layers sunken sense; they navigate away on press |

### Icon cell

| Spec | Value |
|---|---|
| Size | **35 × 35** |
| Fill | `#CDCDCD` |
| Bevel | **raised** |
| Glyph | effect icon **20 × 20**, centered, black |

### Label cell

| Spec | Value |
|---|---|
| Flex | `1` |
| Height | **35** |
| Pad | **`0 10`** |
| Fill | `#CDCDCD` |
| Bevel | **raised** |
| Font | **18px**, black |
| Text | effect display name (`Dithering`, `ASCII`, `Glitching`, `Curves`, `RGB channels`, …) |

### Hover / press

| State | Icon cell | Label cell |
|---|---|---|
| Idle | raised, `#CDCDCD` | raised, `#CDCDCD` |
| Hover | both cells → hover gray wash (`--bg-hover`) | same |
| Active (mouse down) | — | **pressed** bevel (outset / swapped) |

No lilac highlight. No whole-row outline.

## A3. Card order (typical)

1. Dithering (if catalog has dithering)  
2. ASCII (if present)  
3. Glitching (if present)  
4. Other algorithms (Curves, RGB channels, Glow, CRT, Adjustments, Detail, Blur/Noise, CUBE LUT, Invert, Threshold, Posterize, …) — catalog-driven labels  
5. Preset rows (same card chrome; dithering icon; `title` = hint)

Loading state: a lone label-style status cell (“Loading…”) is acceptable until catalog arrives.

## A4. Pattern actions under chooser

Same block as settings (see §B5). Wrapped with pad **`10 10 10`**, full width, below the card list inside the scroll area.

---

# Part B — Settings (active effect)

Shown when a filter exists on the selected context (`selectedLayer.filters[0]` drives the editor).

## B1. Body layout

```text
titlebar (effect name)
┌─ scroll ────────────────────────────────────┐
│ body pad: 10 left/right, 10 top, 0 bottom   │
│                                             │
│  [settings stack — gap 10]                  │
│                                             │
│ pattern-actions-wrap pad 10                 │
│  [btn][btn][btn][btn]  h 30, gap 6          │
└─────────────────────────────────────────────┘
```

| Spec | Value |
|---|---|
| Body | pad **`10 10 0`** |
| Content stack | column, **`gap: 10`** (`.effect-settings-content`) |
| Background | `#CDCDCD` through the panel |

Editors render inside that content stack (sliders, dropdowns, sections, checkboxes).

## B2. Sections (grouped params)

Used when an editor splits groups (e.g. Adjust):

| Spec | Value |
|---|---|
| Section | column, gap **10** |
| Between sections | next section gets **`margin-top: 6`**, **`padding-top: 10`**, **top border black 1.5** |
| Section title | margin 0; font **13**; weight ~700; letter-spacing **0.02em**; color **`#555`** |

## B3. Standard param building blocks

### Param group

| Spec | Value |
|---|---|
| Wrapper | `margin-bottom: 10` (`.param-group`) |
| Typical contents | optional label + dropdown and/or slider |

### Slider (horizontal retro)

Full spec in `CONTROLS_DROPDOWN_SLIDER.md`. In this panel:

- Label 12px lowercase above  
- Track 6px + carriage + value box 36×18  
- Group spacing ~10 below  

### Dropdown

Full dropdown spec in controls doc. In settings: usually **full width** of body (not the 160 max used in Layers blend). Optional 12px lowercase label above. Field height **20**.

Algorithm selector extras (Dither):

| Spec | Value |
|---|---|
| Tradeoff line under dropdown | margin **`2 0 6`**; 13px; `#555`; ellipsis nowrap |
| Pref chip row | margin **`4 0 2`**; gap **6 / 10**; chips height **20**, pad **`0 6`**, white face, black 1.5, raised-ish inset shadow; pressed chip face `#CDCDCD` |
| “Show hidden” | 12px `#555`; checkbox gap 4 |

### Text / number field

| Spec | Value |
|---|---|
| Full width | height **20**; pad **`0 6`**; white; black 1.5; 13px |
| Compact | width **52**; height **20**; pad **`2 4`**; centered 13px |
| Focus | no glow — keep border |

### Checkbox row

| Spec | Value |
|---|---|
| Layout | flex, `align-items: center`, **`gap: 8`** |
| Margin bottom | **10** |
| Font | 14 |
| Checkbox | 14×14 square chrome (shared form style) |

### Hints

| Spec | Value |
|---|---|
| Body hint | 13px; line-height 1.35; black; **no** fake text-stroke (lighter than UI chrome) |
| Summary / section-style hint | `#555` + normal UI stroke |

### Threshold / map-style row

| Spec | Value |
|---|---|
| Column gap | **4** |
| Label | 13px |
| Controls row | flex, gap **6**, align center |
| Inputs in row | flex 1; compact fields may go full width of their slot |

### Small raised text chips (`filter-add-btn`)

| Spec | Value |
|---|---|
| Pad | **`2 8`** |
| Font | 13 |
| Face | `#CDCDCD` + raised bevel |
| Hover | `--bg-hover` |
| Active | pressed bevel |

## B4. What changes per effect (structure only)

Exact knobs differ by editor; chrome stays the same:

| Editor | Typical structure |
|---|---|
| Dithering | Algorithm dropdown (+ tradeoff/prefs) → sliders / toggles / file pickers in param groups |
| Glitching | Type dropdown → param sliders |
| Curves | Graph + channel controls (square graph area; keep 13px scroll gutter stable) |
| RGB channels | Channel sliders / inputs |
| Glow / CRT / Adjust / Detail / BlurNoise / ASCII / CUBE LUT | stacks of sliders, dropdowns, checkboxes, sections |

Do not invent a second visual language per effect — only the parameter list changes.

## B5. Pattern action buttons (chooser + settings)

Always at the **bottom of the scroll content** (not a fixed footer).

```text
┌─ wrap pad 10 ───────────────────────────────┐
│ [export][import][save][apply]               │
│   each flex 1, height 30, gap 6             │
└─────────────────────────────────────────────┘
```

| Spec | Value |
|---|---|
| Wrap | pad **`10`** all sides; width 100%; box-sizing border-box |
| Row | flex; stretch; **`gap: 6`**; pad 0; width 100% |
| Each button | `flex: 1 1 auto`; min-width 0; height **30**; pad 0; border none; fill `#CDCDCD`; **raised** bevel; center content |
| Icon | **16 × 16** (export / import / save / layers) |
| Hover | `--bg-hover` |
| Disabled | opacity **0.45** (when no target layer) |
| Tooltip | short label on each |

Order left → right: **Export**, **Import**, **Save**, **Apply** (Apply uses layers icon).

---

## 2. Mode switch logic (UI)

| Condition | Mode | Titlebar title |
|---|---|---|
| No layer / no filters on context | **Chooser** | `Effect` |
| Filter present | **Settings** | Effect-specific (`Dithering`, `Glitching`, …) |

Clearing selection in Layers (add layer / toggle deselect) returns Effect to **Chooser**.

---

## 3. Measurement cheat sheet

### Chooser

| Element | Value |
|---|---|
| List pad | 12 vertical, 0 horizontal |
| Card gap | **6** |
| Card width | `100% - 20` (10 inset each side) |
| Card height | **35** |
| Icon cell | **35×35**, glyph **20×20** |
| Label pad | **0 10**, font **18** |
| Hover | both cells wash |
| Press | label → pressed bevel |

### Settings

| Element | Value |
|---|---|
| Body pad | **10 10 0** |
| Content gap | **10** |
| Section gap | 10; between sections +6 mt, +10 pt, top rule |
| Section title | 13 / `#555` |
| Param group mb | 10 |
| Checkbox gap | 8; mb 10 |
| Scroll gutter | **13** right always |
| Pattern wrap | pad 10 |
| Pattern buttons | h **30**, gap **6**, icons **16** |

---

## 4. iced rebuild notes

1. One panel shell; swap chooser list vs settings body.  
2. Chooser cards = two raised cells (35 icon + label), width inset 10+10, gap 6, list pad 12 0.  
3. Settings = gray body pad 10, stack gap 10, reuse shared Slider/Dropdown/checkbox chrome.  
4. Pattern row inside scroll, four equal raised 30px buttons.  
5. Keep scroll gutter 13 always when Curves (or any aspect-ratio widget) is present.

### Done when

- Empty Effect window shows centered-inset Mac cards like Layers rows, but with **6** gap and **12** vertical list pad and **20×20** icons.  
- Active effect shows a gray padded form of sliders/dropdowns, not a different theme.  
- Bottom pattern buttons match raised 30px chrome.
