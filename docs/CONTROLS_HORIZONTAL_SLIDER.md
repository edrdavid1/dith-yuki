# Horizontal retro slider — exact sizes & padding

Dedicated handoff for the **effect-settings horizontal slider** (label + track + carriage + value box). Not the Layers opacity popup variant (notes at the end). Not the vertical spin.

All units **px**. Border width **1.5**. Radius **0**.

| Token | Value |
|---|---|
| Track fill | `#999999` |
| Value box fill | `#FFFFFF` |
| Carriage fill | `#8181FF` |
| Border / ink | `#000000` |
| Label / value text | `#000000` |

---

## 1. Outer control (padding map)

```text
┌─ slider-control ─────────────────────────────────────┐
│ margin-bottom: 10                                    │
│                                                      │
│  label  (12px lowercase)                             │
│  margin-bottom: 2                                    │
│                                                      │
│  ┌─ slider-row (gap: 8) ───────────────────────────┐ │
│  │                                                 │ │
│  │  [======== track flex ========]  [value 36×18]  │ │
│  │         ↑ no width:100%           flex 0 0 36   │ │
│  │                                                 │ │
│  └─────────────────────────────────────────────────┘ │
└──────────────────────────────────────────────────────┘
```

| Element | Padding / margin / size |
|---|---|
| Control group | `margin-bottom: **10**`; column flex; no other pad |
| Label | font **12**, lowercase, black; `margin-bottom: **2**`; no side pad |
| Row | flex, `align-items: center`, **`gap: 8`**, `width: 100%`, `min-width: 0` |
| Track | `flex: 1 1 auto`, `min-width: 0`, `width: auto` — **never** `width: 100%` |
| Value box | fixed **`flex: 0 0 36`** — never grows |

**Why track is not `width: 100%`:** with the value box beside it, `100%` makes the track as wide as the full row, overflows under/past the box, and the carriage overshoots the visible bar ends.

Vertical space for the carriage is **outside** the track box — the row does **not** add extra padding for the thumb. Parent panels must allow overflow (or give the row enough vertical room). Carriage extends **11** above and **18** below the 6px track (see §3).

---

## 2. Track

| Property | Value |
|---|---|
| Height | **6** |
| Fill | `#999999` |
| Border | **1.5** solid black |
| Radius | **0** |
| Position | `relative` (carriage is absolutely positioned inside) |
| Overflow | **`visible`** (required) |
| Cursor | pointer |
| Hit area | entire track; click/drag anywhere |

Track border is part of the box. Carriage end alignment uses the track’s **layout width** `W` (the width you measure for positioning — same box the border sits on).

---

## 3. Carriage (thumb) — fit relative to track

### Constants (do not change)

| Name | Value | Role |
|---|---|---|
| `THUMB_W` | **16** | Carriage width |
| `THUMB_H` | **35** | Layout / hit box height |
| `END_INSET` | **8** (`THUMB_W / 2`) | Center inset from each track end at min/max |
| `TOP_OFFSET` | **−11** | Top of carriage vs top of track |
| Asset viewBox | 16×29 | SVG intrinsic; draw into 16×35 box |
| Displayed image | **16 × 35** | `pointer-events: none` |

### Vertical fit

```text
 y = -11  ┌──────── carriage 16×35 ────────┐
          │                               │
 y =  0   │────── track top ──────────────│
          │####### track h=6 #######│
 y =  6   │────── track bottom ───────────│
          │         (point down)          │
 y = 24   └───────────────────────────────┘
```

| Measurement | px |
|---|---|
| Carriage top vs track top | **−11** |
| Overhang above track | **11** |
| Overhang below track | **18** (`35 − 11 − 6`) |
| Carriage bottom vs track top | **+24** |

`margin-left` on carriage: **0**. Horizontal centering is **only** via center-anchor (`left = center`, then offset by **−8** / `translateX(-50%)`).

### Horizontal fit (end padding)

Value maps to carriage **center**, not left edge.

| At value | Center X on track | Left edge | Right edge |
|---|---|---|---|
| **min** (ratio 0) | **8** | **0** (flush with track left) | 16 |
| mid (0.5) | `W / 2` | `W/2 − 8` | `W/2 + 8` |
| **max** (ratio 1) | **`W − 8`** | `W − 16` | **`W`** (flush with track right) |

Travel range for the center = `W − 16` (= `W − 2×END_INSET`).

```text
|←—————— W (track width) ——————→|
|8px|←—— usable travel ——→|8px|
|   center moves only here     |
|[◆]                        [◆]|
 min                        max
```

### Math (copy)

```rust
const THUMB_W: f32 = 16.0;
const THUMB_H: f32 = 35.0;
const END_INSET: f32 = 8.0;
const TOP_OFFSET: f32 = -11.0;
const TRACK_H: f32 = 6.0;

fn end_pad_ratio(track_w: f32) -> f32 {
    if track_w <= 0.0 { return 0.0; }
    (END_INSET / track_w).min(0.45)
}

fn visual_ratio(value_01: f32, pad: f32) -> f32 {
    let pad = pad.clamp(0.0, 0.45);
    let r = value_01.clamp(0.0, 1.0);
    pad + r * (1.0 - 2.0 * pad)
}

/// Top-left of the 16×35 carriage box.
fn carriage_top_left(
    value: f32, min: f32, max: f32,
    track_x: f32, track_y: f32, track_w: f32,
) -> (f32, f32) {
    let t = if max > min { ((value - min) / (max - min)).clamp(0.0, 1.0) } else { 0.0 };
    let pad = end_pad_ratio(track_w);
    let center_x = track_x + visual_ratio(t, pad) * track_w;
    (center_x - THUMB_W * 0.5, track_y + TOP_OFFSET)
}

fn value_ratio_from_x(client_x: f32, track_left: f32, track_w: f32) -> f32 {
    if track_w <= 0.0 { return 0.0; }
    let pad = end_pad_ratio(track_w);
    let visual = ((client_x - track_left) / track_w).clamp(0.0, 1.0);
    let usable = 1.0 - 2.0 * pad;
    if usable <= 0.0 { return 0.0; }
    ((visual - pad) / usable).clamp(0.0, 1.0)
}
```

Re-measure `track_w` on resize. `END_INSET` stays **8** forever; only `pad = 8/W` changes.

### Carriage SVG

```svg
<svg width="16" height="29" viewBox="0 0 16 29" fill="none" xmlns="http://www.w3.org/2000/svg">
  <path d="M15.25 0.75V14.4678L8 18.1582L0.75 14.4678V0.75H15.25Z" fill="#8181FF" stroke="black" stroke-width="1.5"/>
  <path d="M7.5 5V12.5" stroke="black" stroke-width="1.5"/>
  <path d="M11.25 5V12.5" stroke="black" stroke-width="1.5"/>
  <path d="M1.5 1.5V14L3 14.7646V3H14.5V1.5H1.5Z" fill="white"/>
</svg>
```

Point faces **down**. Stroke 1.5 black; lilac body; white top-left highlight; two grip lines.

---

## 4. Value input box (must match)

Sits to the **right** of the track with row **`gap: 8`**.

| Property | Value |
|---|---|
| Width | **36** (fixed; `flex: 0 0 36`) |
| Height | **18** |
| Fill | `#FFFFFF` |
| Border | **1.5** solid `#000` |
| Radius | **0** |
| Padding | **`0 4`** |
| Inner highlight | `inset 1px 1px 0 #999` (top-left) |
| Font | **12**, centered, black |
| Focus | no purple ring / no fat outline — keep field chrome |
| Align in row | vertically centered with track (`align-items: center`) |

Default display: `value` with **2** decimal places (`"2.00"`). Editable text field (not a dead label).

### Value box interaction

| Input | Behavior |
|---|---|
| Focus | edit current formatted text |
| Enter / blur | parse float (strip `%`); invalid → revert; else clamp+snap to step; commit |
| Escape | revert; blur |
| ↑ / ↓ | nudge by display precision (`10^-n` from digits shown; integer → step 1) |

```rust
fn clamp_and_snap(raw: f32, min: f32, max: f32, step: f32) -> f32 {
    let c = raw.clamp(min, max);
    if step <= 0.0 { return c; }
    ((c / step).round() * step).clamp(min, max)
}
```

---

## 5. Full size checklist

| Piece | Spec |
|---|---|
| Group margin-bottom | 10 |
| Label font / margin-bottom | 12 / 2 |
| Row gap (track ↔ value) | **8** |
| Track height | **6** |
| Track border | 1.5 |
| Track flex | `1 1 auto`, min-width 0 |
| Track overflow | visible |
| Carriage box | **16 × 35** |
| Carriage top | track_top **− 11** |
| End inset (center) | **8** each side |
| Value box | **36 × 18** |
| Value pad | **0 4** |
| Value font | 12 centered |
| Row gap after track before box | 8 (only gap) |

### Wrong vs right

| Wrong | Right |
|---|---|
| Track `width: 100%` beside value box | Track `flex: 1`, box fixed 36 |
| Carriage clipped by track | `overflow: visible` |
| Min centers at 0 (half off) | Min center at **8** |
| Min left edge inset by 8 inside | Min left edge at **0** |
| Value box 32×20 or growing | **36×18**, flex none |
| Extra padding on row for thumb height | No extra pad; thumb paints outside |
| End inset scales with value range | Always **8px**; only `W` changes ratio |

---

## 6. Pointer / drag

- Pointer down on track → capture; jump to X; emit immediately  
- Move → map through `value_ratio_from_x` + snap; emit every move  
- Up/cancel → release capture  
- Sync from external value **only when not dragging**

---

## 7. Layers opacity popup variant (reference only)

Not this control, but related:

| Diff | Opacity popup track |
|---|---|
| Track height | **5** (not 6) |
| Carriage `top` | **−11.5** (not −11) |
| Popup pad | 8; popup width 160 |
| No value box in the popup | value stays in the 40–50×20 field in the controls bar |

Main effect sliders use **§1–6** (6px / −11 / 36×18).

---

## 8. iced notes

1. Row: `Space`/`Row` with track (`Fill`) + value (`Fixed(36)`), spacing **8**.  
2. Draw track 6px; place image carriage with top-left from `carriage_top_left`.  
3. Do not use stock `slider` widget chrome.  
4. Parent must not clip; carriage needs vertical room (~11 above + 18 below the bar).
