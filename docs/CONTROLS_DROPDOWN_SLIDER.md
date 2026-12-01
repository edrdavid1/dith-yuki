# Dropdown + Retro Slider — iced 0.14 control specs

Self-contained handoff for the two custom controls. Paste into the Rust app. Matches Dither Yuki chrome.

Shared palette used here:

| Token | Value |
|---|---|
| Gray (chrome) | `#CDCDCD` |
| Dark gray (track) | `#999999` |
| White (fields) | `#FFFFFF` |
| Black | `#000000` |
| Label | `#555555` |
| Primary / carriage | `#8181FF` |
| Border width | `1.5` |
| Radius | `0` |

**Raised bevel:** white top+left, black bottom+right (nested padding).  
**Sunken bevel:** black top+left, white bottom+right on a white face.

---

## 1. Dropdown menu

Do **not** use a stock native select / default iced `pick_list` look. Build a custom control.

### Closed control (anatomy)

```text
 optional label 12px lowercase (same as slider label)
┌──────────────────────────────┬──────┐
│ Floyd–Steinberg              │  ▾   │  ← total height 20
│  sunken white face           │raised│
└──────────────────────────────┴──────┘
         flex grow                    20×20
```

| Part | Spec |
|---|---|
| Wrapper | full width (or compact: `flex:1`, `max-width: 160` for blend-mode style) |
| Optional label above | 12px, lowercase, black, margin-bottom 2 — same as slider label |
| Field row | height **20**, flex row, no outer border on the row itself |
| Text face | white `#FFF`, **sunken** bevel, pad left **8**, pad right ~24 so text clears arrow, 14px black text, single line, ellipsis |
| Arrow button | **20×20**, gray `#CDCDCD` face, **raised** bevel, flush against the face (no divider line) |
| Arrow glyph | pixel chevron SVG, drawn ~**10×10** centered in the 20×20 cell |
| Disabled | whole control opacity **0.5**, cursor not-allowed |
| Hit target | entire field row toggles open; arrow also toggles (don’t double-fire) |
| Keyboard | focused field: Enter / Space toggles |

Arrow SVG (store as asset; display at ~10×10 inside the 20×20 button):

```svg
<svg width="22" height="20" viewBox="0 0 22 20" fill="none" xmlns="http://www.w3.org/2000/svg">
  <path d="M13 14H11V12H13V14ZM11 12H9V10H11V12ZM15 12H13V10H15V12ZM9 10H7V8H9V10ZM17 10H15V8H17V10ZM7 8H5V6H7V8ZM19 8H17V6H19V8Z" fill="black"/>
</svg>
```

### Open menu (overlay)

```text
 field (closed) ─────────────────
 ┌───────────────────────────────┐ ← black 1.5 frame
 │ error diffusion               │ ← group header (optional)
 │ Floyd–Steinberg               │ ← active = black bg / white text
 │ Atkinson                      │ ← hover = black bg / white text
 │ …                             │
 └───────────────────────────────┘
   \___ hard shadow +2,+2 @ 30% black
```

| Part | Spec |
|---|---|
| Position | overlay / portal: **fixed** to viewport (or window root), not clipped by panel scroll |
| Default anchor | `top = field.bottom`, `left = field.left` |
| Width | **exact field width** |
| Max height | **220**; scroll inside if taller |
| List padding | `2` vertical on the list |
| Chrome | fill `#CDCDCD`, border black **1.5**, radius 0 |
| Shadow | hard offset `(2, 2)`, color `rgba(0,0,0,0.3)` — no blur |
| z-order | above panels (e.g. 10000) |

**Flip / clamp** (viewport pad = **6**):

1. Prefer open **below** the field.
2. If it would clip the bottom, and there is room above, open **above** (`top = field.top - menuHeight`).
3. Else clamp vertically into the viewport.
4. If it would clip the right, shift left; never go past pad on the left.
5. Measure twice if needed (after first layout) so flip uses real menu height.

**Rows**

| Kind | Spec |
|---|---|
| Option | pad `4` vertical × `8` horizontal, 14px black text |
| Hover | background **black**, text **white** |
| Selected (`active`) | same as hover (black / white) — even when not hovered |
| Disabled | opacity **0.45**; hover must **not** invert |
| Group header | when `group` changes vs previous option: non-clickable label, pad `6 8 2`, **12px**, weight 800, color `#555`, **lowercase** |

**Dismiss**

- Click outside field + menu
- Escape
- Scroll / wheel **outside** the menu (scrolling inside the menu must not close it)
- Selecting an enabled option closes and commits

**Data model**

```text
Option { value, label, disabled?, tooltip?, group? }
```

`value` is what you store; `label` is what you show. If `value` is missing from options, show the raw value string in the closed face.

### iced notes (dropdown)

- Custom widget + overlay layer; do not rely on unstyled `pick_list`.
- Closed face = sunken container + text; arrow = raised 20×20 button.
- Menu = floating container with scroll; invert row colors on hover/active.

---

## 2. Retro slider

**Full padding, carriage fit, and value-box sizes live in:**

**`docs/CONTROLS_HORIZONTAL_SLIDER.md`**

Use that file to rebuild the horizontal slider. Short reminder: label mb 2; row gap **8**; track h **6** `flex:1` overflow visible; carriage **16×35** at top **−11**, end inset center **8**; value box **36×18** pad `0 4`.

### Carriage position relative to the track (summary — see dedicated file for full spec)

The carriage is **not** a centered knob sitting on the bar. It is a tall lilac “house” that **straddles** the track, anchored by its **horizontal center**, with a fixed pixel end inset so min/max visually kiss the track ends.

Constants (do not invent different ones):

| Constant | Value | Meaning |
|---|---|---|
| `THUMB_W` | **16** | Carriage width (px) |
| `THUMB_H` | **35** | Carriage layout height (px); SVG asset is 16×29, displayed in a 16×35 box |
| `END_INSET` | **8** (`THUMB_W / 2`) | At min/max, carriage **center** is this many px in from each track end |
| `TOP_OFFSET` | **−11** | Carriage top edge relative to track **top** (main effect sliders, 6px track) |
| Track height | **6** | Main slider track |
| Track overflow | **visible** | Required — carriage sticks out of the track box |

#### Vertical (side view)

Track is the thin bar. Carriage hangs mostly below and a bit above.

```text
                 ← carriage top
        ┌──────────────┐  y = track_top - 11
        │              │
        │   carriage   │  height 35
  ──────│──────────────│──────  y = track_top      ┐
  track │##############│ track  height 6           │ bar
  ──────│──────────────│──────  y = track_top + 6  ┘
        │              │
        │   (point)    │
        └──────────────┘  y = track_top - 11 + 35
                          = track_top + 24
```

Exact numbers for the **main** slider (track h=6, `top: -11`):

| Edge | Y relative to track top |
|---|---|
| Carriage top | **−11** |
| Track top | **0** |
| Track bottom | **+6** |
| Carriage bottom | **+24** |
| Overhang above track | **11** |
| Overhang below track | **18** (`24 − 6`) |

Opacity popup variant (thinner 5px track) uses `top: -11.5` instead of `-11`. Prefer **−11** with the 6px track for effect params.

In iced: position the carriage image so its **top-left** is at `(center_x - 8, track_y - 11)`, size `16×35`.

#### Horizontal (top view) — center anchor + end inset

The value maps to the carriage **center**, not its left edge.

```text
track left                                         track right
|←—————— track width W px ——————————————————————→|
|                                                  |
|  [carriage]                                      |   MIN (value ratio = 0)
|  └── center at x = 8                             |
|  left edge at x = 0  (flush with track left)     |
|                                                  |
|                      [carriage]                  |   MID (ratio = 0.5)
|                      └── center at x = W/2       |
|                                                  |
|                                      [carriage]  |   MAX (ratio = 1)
|                         center at x = W - 8 ──┘  |
|                         right edge at x = W      |
```

At **min**: center = `8`, left edge = `0` → outer left of carriage aligns with track left.  
At **max**: center = `W - 8`, right edge = `W` → outer right aligns with track right.  

That is intentional: the carriage **straddles / kisses** the ends. It must **not** be inset so the whole 16px sits inside the track, and must **not** be centered on 0 / W (which would hang half off).

#### Formulas (copy exactly)

```rust
const THUMB_W: f32 = 16.0;
const THUMB_H: f32 = 35.0;
const END_INSET: f32 = 8.0;   // THUMB_W / 2
const TOP_OFFSET: f32 = -11.0;
const TRACK_H: f32 = 6.0;

/// Fixed px inset → fraction of this track's width (capped).
fn end_pad_ratio(track_w: f32) -> f32 {
    if track_w <= 0.0 { return 0.0; }
    (END_INSET / track_w).min(0.45)
}

/// Logical value 0..1 → X of carriage CENTER as fraction of track width.
fn visual_ratio(value_01: f32, pad: f32) -> f32 {
    let pad = pad.clamp(0.0, 0.45);
    let r = value_01.clamp(0.0, 1.0);
    pad + r * (1.0 - 2.0 * pad)
}

/// Where to draw the carriage (top-left of the 16×35 box).
fn carriage_top_left(value: f32, min: f32, max: f32, track_x: f32, track_y: f32, track_w: f32) -> (f32, f32) {
    let value_01 = if max > min { ((value - min) / (max - min)).clamp(0.0, 1.0) } else { 0.0 };
    let pad = end_pad_ratio(track_w);
    let center_x = track_x + visual_ratio(value_01, pad) * track_w;
    let left = center_x - THUMB_W / 2.0; // == center_x - 8
    let top = track_y + TOP_OFFSET;      // track_y - 11
    (left, top)
}

/// Pointer X on the track → value 0..1 (inverse of visual_ratio).
fn value_ratio_from_x(client_x: f32, track_left: f32, track_w: f32) -> f32 {
    if track_w <= 0.0 { return 0.0; }
    let pad = end_pad_ratio(track_w);
    let visual = ((client_x - track_left) / track_w).clamp(0.0, 1.0);
    let usable = 1.0 - 2.0 * pad;
    if usable <= 0.0 { return 0.0; }
    ((visual - pad) / usable).clamp(0.0, 1.0)
}

fn clamp_and_snap(raw: f32, min: f32, max: f32, step: f32) -> f32 {
    let c = raw.clamp(min, max);
    if step <= 0.0 { return c; }
    ((c / step).round() * step).clamp(min, max)
}
```

Worked example: track width `W = 200`.

| Value ratio | Center X | Carriage left (`center − 8`) | Carriage right |
|---|---|---|---|
| 0 (min) | 8 | 0 | 16 |
| 0.5 | 100 | 92 | 108 |
| 1 (max) | 192 | 184 | 200 |

`pad = 8/200 = 0.04`. Midpoint stays geometric center because pad is symmetric.

Pointer mapping uses the **same** padded range: clicking at the track’s left end (`visual=0`) still reports value 0 only after the inverse maps through the pad — clicking at x=`track_left + 8` is true min; clicking left of that still clamps to min. Clicking at `track_left + W - 8` is max.

Re-measure `track_w` on resize; `END_INSET` stays **8px** (pad ratio shrinks on wider tracks).

#### Carriage SVG asset

```svg
<svg width="16" height="29" viewBox="0 0 16 29" fill="none" xmlns="http://www.w3.org/2000/svg">
  <path d="M15.25 0.75V14.4678L8 18.1582L0.75 14.4678V0.75H15.25Z" fill="#8181FF" stroke="black" stroke-width="1.5"/>
  <path d="M7.5 5V12.5" stroke="black" stroke-width="1.5"/>
  <path d="M11.25 5V12.5" stroke="black" stroke-width="1.5"/>
  <path d="M1.5 1.5V14L3 14.7646V3H14.5V1.5H1.5Z" fill="white"/>
</svg>
```

Display in a **16×35** box (same as production CSS). Point of the house faces **down**, below the track.

#### Checklist — wrong vs right

| Wrong | Right |
|---|---|
| Knob center on track midline, fully inside bar | Tall carriage straddling bar (`top = track_y − 11`) |
| Min places left edge inset by 8px inside track | Min places **center** at 8 → left edge at track left (0) |
| `left = ratio * (W - 16)` without centering | `center = pad + ratio*(W−2*pad)`, then `left = center − 8` |
| Clip overflow on track | `overflow: visible` / no clip on track container |
| Different inset per min/max range | Same **8px** inset for every slider; only track width changes pad ratio |

### Value box

| Property | Value |
|---|---|
| Size | **36 × 18**, flex-shrink 0 |
| Fill | white |
| Border | black 1.5 |
| Inner highlight | optional `inset 1px 1px 0 #999` (top-left) |
| Text | 12px, centered, black |
| Focus | no fat purple ring — keep chrome; subtle or none |

### Interaction

| Input | Behavior |
|---|---|
| Pointer down on track | capture pointer; jump to X; start drag; emit value immediately |
| Pointer move | while captured, map X → snapped value; emit every move (no second debounce inside the widget) |
| Pointer up / cancel | release capture |
| External prop change | sync local value **only if not dragging** |
| Value box focus | enter edit mode with current formatted text |
| Type + Enter / blur | parse float (strip `%`); invalid → revert; else clamp+snap and commit |
| Escape in box | revert text, end edit |
| ArrowUp / ArrowDown in box | nudge by **display precision**: step = `10^-n` where `n` = digits after decimal in the shown text (integer text → step 1); clamp to min/max; commit |

Format default: fixed-point with `decimals` default **2**.

### Arrow nudge helper

```rust
fn decimal_places_from_text(raw: &str) -> Option<usize> {
    let s = raw.trim().trim_end_matches('%');
    if s.is_empty() || matches!(s, "-" | "+" | "." | "-." | "+.") {
        return None;
    }
    // Accept integers, "1.", "1.0", ".5", "-.25"
    let dot = s.find('.')?;
    // if no dot → Some(0) — handle separately
    Some(s.len() - dot - 1)
}

// If no '.' in a valid number → decimals = 0, step = 1
// Else step = 10^(-decimals)
```

### iced notes (slider)

- Custom widget or `mouse_area` over a drawn track + `image` carriage + `text_input` value box.
- Stock `slider` widget will not match — replace it.
- Keep carriage as a PNG/SVG asset; drawing the path by hand is optional.

---

## 3. Vertical spin (separate doc)

The vertical up/value/down number control is documented on its own:

**`docs/CONTROLS_VERTICAL_SPIN.md`**

(Not a vertical track+carriage — different widget.)
