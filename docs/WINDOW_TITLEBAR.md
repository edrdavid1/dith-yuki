# Internal window header (panel titlebar)

This is the **in-app panel chrome** — Layers, Effect, Color Lab, Preview, dialogs — **not** the OS / application titlebar.

Figma reference name: `heder-of-window`. One shared component, three layouts.

---

## 1. What it is

A **20px-tall** gray strip across the top of every internal window:

- Fill `#CDCDCD`
- Bottom edge: full black **1.5** rule (separates header from body)
- No top/side borders on the bar itself (the **panel frame** draws the outer black 1.5 around the whole window)
- Horizontal **ridge stripes** flanking the title (classic Mac look)
- Square **14×14** controls
- Title text centered in the stripe band
- Cursor: **grab** (drag panel / undock)

```text
Panel outer frame (black 1.5) ─────────────────────────────┐
┌─────────────────────────────────────────────────────────┤
│ ▢ ═══════ Title ═══════ ▢     ← THIS header (20px)      │
├─────────────────────────────────────────────────────────┤
│                                                         │
│                     window body                         │
│                                                         │
└─────────────────────────────────────────────────────────┘
```

When the panel is docked inside a tab host that already paints this chrome, omit a second titlebar (`hideChrome`). When floated, the floating shell owns the floating variant; hide any nested docked titlebar.

---

## 2. Exact bar metrics

| Property | Value |
|---|---|
| Height | **20** (also `min-height` and `max-height` locked to 20) |
| Fill | `#CDCDCD` |
| Bottom border | **1.5 solid #000** only (no other sides) |
| Horizontal padding | **3** (`padding: 0 3`) |
| Item gap | **2** |
| Align | flex row, `align-items: center`, `justify-content: flex-start` |
| User select | none |
| z-index (docked) | 1 |
| z-index (floating) | **9999** + `translateZ(0)` (stay above canvas hit-testing) |

Body under a dialog-style window often uses pad **10** (`.window-body`) — that is body, not header.

---

## 3. Three variants

### A. Docked (sidebar panels)

```text
[ □ ]  ════ Title ════  [ □ ]
 14     stripes title stripes  14
```

Order left → right:

1. Square button (14×14) — opens panel menu  
2. Ridge strip (flex grow)  
3. Title  
4. Ridge strip (flex grow)  
5. Square button (14×14) — same menu  

Both squares are interactive when a menu is available (move side / pop out / dock back).

### B. Floating (separate OS / popout window)

```text
[ × ][ − ][ □ ]  ════ Title ════
 14  14  14      stripes title stripes
```

Order left → right:

1. Close (14×14)  
2. Minimize (14×14) — optional if handler provided  
3. Zoom / maximize (14×14) — optional; uses **same square glyph** as docked squares  
4. Ridge strip  
5. Title  
6. Ridge strip  

No trailing square on the right.

Action cluster gap: **2** between close / min / zoom.

### C. Dialog

```text
[ × ]  ════ Title ════  [ □ ]
```

- Close on the left  
- Stripes + title  
- Decorative square on the right (**non-button** / aria-hidden)  

---

## 4. Title text

| Property | Value |
|---|---|
| Font | GranaPadano / UI font |
| Size | **14** |
| Weight | **800** |
| Color | `#000` |
| Pad | **`0 6`** horizontal |
| Line height | **1** |
| White space | nowrap |
| Flex | shrink 0 |
| Pointer events | **none** (clicks fall through to the bar for drag) |

Examples: `"Layers"`, `"Effect"`, `"Color Lab"`, `"Preview"`, dialog names.

---

## 5. Ridge stripes (critical look)

Two bands, one on each side of the title. They fill all leftover horizontal space.

| Property | Value |
|---|---|
| Flex | `1 1 0` (both sides grow equally) |
| Min width | **4** |
| Height | **14** (vertically centered in the 20px bar) |
| Margin | **`0 2`** (horizontal) |
| Pointer events | none |

**Four** horizontal black hairlines inside that 14px band:

```text
14px tall band:
  ·  line 1 (stroke = border width 1.5)
  ·  gap
  ·  line 2
  ·  gap
  ·  line 3
  ·  gap
  ·  line 4
```

Geometry used in production (so all four lines fit without clipping):

```text
lines_inset  = 0.1
border_w     = 1.5
period       = (13.4 - border_w) / 3     // ≈ 3.9667
```

Line `i` (i = 0..3) starts at `inset + i * period` and is `border_w` thick, then transparent until the next start. Last stroke ends near **13.5** within the 14px band.

In CSS this is a `linear-gradient` to bottom. In iced, draw four 1.5px-tall black rectangles across the stripe width with the same spacing, or a repeating pattern with period ≈ 3.97 and stroke 1.5 starting at 0.1.

Do **not** use three lines or evenly spaced 4px repeats that clip the fourth stroke — the tuned period above is intentional.

---

## 6. Controls (14×14)

All header controls share:

| Property | Value |
|---|---|
| Hit size | **14 × 14** |
| Pad / margin / border | 0 / none |
| Background of button | transparent (glyph provides the art) |
| Active | opacity **0.7** |
| Flex | shrink 0 |

### Square / zoom glyph

```svg
<svg width="14" height="14" viewBox="0 0 14 14" fill="none" xmlns="http://www.w3.org/2000/svg">
  <rect x="0.75" y="0.75" width="12.5" height="12.5" stroke="black" stroke-width="1.5"/>
  <path d="M10 4V10H4" stroke="white" stroke-width="1.5"/>
  <path d="M4 10.75V4H10.75" stroke="black" stroke-width="1.5"/>
</svg>
```

Black outer square + inner L bevel (white + black). Drawn at **14×14**.

### Close glyph

```svg
<svg width="14" height="14" viewBox="0 0 14 14" fill="none" xmlns="http://www.w3.org/2000/svg">
  <path d="M3.5 3.5L7 7L10.5 10.5" stroke="black" stroke-width="2"/>
  <path d="M10.5 3.5L7 7L3.5 10.5" stroke="black" stroke-width="2"/>
  <rect x="0.75" y="0.75" width="12.5" height="12.5" stroke="black" stroke-width="1.5"/>
</svg>
```

### Minimize glyph

```svg
<svg width="14" height="14" viewBox="0 0 14 14" fill="none" xmlns="http://www.w3.org/2000/svg">
  <rect x="0.75" y="0.75" width="12.5" height="12.5" stroke="black" stroke-width="1.5"/>
  <path d="M3.1 7H11.1" stroke="black" stroke-width="2"/>
</svg>
```

Images inside close/min/zoom: `pointer-events: none`, display block 14×14.

---

## 7. Panel menu (from docked squares / right-click)

Opened by:

- Clicking a docked square (menu at `square.left`, `square.bottom + 2`)  
- Right-click anywhere on the titlebar  

Only if at least one of: move-to-other-side, pop out, dock back.

| Spec | Value |
|---|---|
| Position | fixed / overlay |
| Min width | **180** |
| Pad | 0 |
| Fill | `#CDCDCD` |
| Border | **asymmetric bevel**: top+left **black** 1.5, right+bottom **white** 1.5 |
| Shadow | hard **`2px 2px 0 rgba(0,0,0,0.3)`** |
| z-index | 10000 |
| Clamp | keep inside viewport with ~4px pad after measure |

### Menu items

| Spec | Value |
|---|---|
| Height | **22** |
| Pad | **`0 12`** |
| Font | 14, black |
| Hover | background **black**, text **white** |
| Align | left, nowrap |

Typical labels:

- `Move to left sidebar` / `Move to right sidebar`  
- `Open in separate window`  
- `Dock back to sidebar`  

Dismiss: outside click, Escape, window resize.

Stop mouse-down propagation on menu items so the titlebar doesn’t start a drag.

---

## 8. Interaction rules

| Action | Behavior |
|---|---|
| Drag on bar (not on buttons) | Move / undock panel (`grab` → dragging) |
| Click docked square | Open panel menu |
| Right-click bar | Open panel menu (if available) |
| Click close (floating/dialog) | Dock back or dismiss |
| Click min / zoom | OS minimize / maximize when wired |
| Title / ridges | Not hit targets for buttons; ridges ignore pointers |

Floating: stop propagation on control mouse-down so drag doesn’t steal the click.

---

## 9. Relation to panel frame

| Piece | Draws |
|---|---|
| Panel / dialog outer box | Black 1.5 on **all four** sides, fill `#CDCDCD` (or list well below) |
| Titlebar | Only **bottom** black 1.5 — acts as the divider under the header |
| Body | Starts immediately under that rule |

Do not put a second full rectangle border around the titlebar alone.

Floating affinity (near dock): optional titlebar tint mix with `#8181FF`, and/or inset double ring on the shell — separate from the default header look.

---

## 10. iced rebuild checklist

1. Fixed-height **20** row, fill `#CDCDCD`, bottom stroke 1.5 black.  
2. Pad `0 3`, gap `2`.  
3. Implement docked / floating / dialog control orders exactly.  
4. Title 14 / 800 / pad `0 6` / no pointer hits.  
5. Two flex ridge regions, height 14, **four** 1.5px black lines with the period formula above.  
6. Controls 14×14 with the three SVGs.  
7. Pressed control opacity 0.7.  
8. Optional menu: asymmetric black/white bevel + hard 2px shadow + 22px invert rows.

### Done when

A docked Layers header reads as: small squares, dense horizontal ridges, Chicago-style title, 20px gray bar with a hard black rule underneath — not a modern flat toolbar and not the OS traffic-light titlebar.
