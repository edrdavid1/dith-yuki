# Vertical spin number — iced 0.14 control spec

Self-contained handoff for the **vertical number spinner** (up / value / down). This is the “vertical slider” chrome used for discrete sizes (e.g. cell W×H, pad) — **not** a vertical track with a carriage. The horizontal retro slider is a different control.

Shared palette:

| Token | Value |
|---|---|
| Gray (button face) | `#CDCDCD` |
| White (value field) | `#FFFFFF` |
| Black | `#000000` |
| Border | `1.5` solid black |
| Radius | `0` |
| Raised bevel | white top+left, black bottom+right |
| Pressed bevel | black top+left, white bottom+right |

---

## 1. Look (anatomy)

```text
        ┌────────────┐
        │     ▴      │  ← raised button, height 20
        ├────────────┤
        │    32      │  ← white value field, height 24
        ├────────────┤
        │     ▾      │  ← raised button, height 20
        └────────────┘
         width = 52
```

Total stacked height: **20 + 24 + 20 = 64**. Width: **52**. No gap between the three parts (`gap: 0`).

Used in rows next to a small field label (`size`, `pad`) with an optional `×` between two spins (width × height).

---

## 2. Parts

### Column shell

| Property | Value |
|---|---|
| Layout | vertical column, stretch children |
| Width | **52** (fixed, flex-shrink 0) |
| Gap | **0** |
| Radius | **0** |

### Up / down buttons

| Property | Value |
|---|---|
| Height | **20** each |
| Width | full column (52) |
| Face | `#CDCDCD` |
| Border | none on the button itself |
| Bevel | **raised** (white top+left, black bottom+right) |
| Hover | same gray family wash (`#CDCDCD` / slight hover gray) — **not** lilac fill |
| Active / pressed | **pressed** bevel (swap light/dark) |
| Disabled | opacity **0.5**, cursor not-allowed |
| Hit content | pixel chevron glyph only (no text) |

### Chevron glyph

| Property | Value |
|---|---|
| Asset | same dropdown arrow SVG |
| Display size | **14 × 12** |
| Placement | centered in the 20px button |
| Rendering | pixelated / crisp |
| Down | SVG as-is (points down) |
| Up | same SVG, **rotate 180°** |

```svg
<svg width="22" height="20" viewBox="0 0 22 20" fill="none" xmlns="http://www.w3.org/2000/svg">
  <path d="M13 14H11V12H13V14ZM11 12H9V10H11V12ZM15 12H13V10H15V12ZM9 10H7V8H9V10ZM17 10H15V8H17V10ZM7 8H5V6H7V8ZM19 8H17V6H19V8Z" fill="black"/>
</svg>
```

### Value field (middle)

| Property | Value |
|---|---|
| Height | **24** |
| Width | 100% of column |
| Fill | white `#FFF` |
| Border | black **1.5**, radius 0 (flat frame — not the dual sunken nest unless you prefer matching text fields) |
| Text | 13px, weight ~800, **centered**, black |
| Padding | `0 2` horizontal |
| Focus | **no** glow / purple ring — outline none |
| Disabled | opacity 0.5 |
| Native spinners | hidden (no browser up/down steppers) |

Display format: integer by default (`decimals = 0`), e.g. `"32"` not `"32.00"`.

### Label

Accessible name on the control (`aria-label` / associated label). Visually the outer row often shows a short caption (`size`, `pad`) beside the spin; the spin’s own label can be screen-reader-only.

---

## 3. Raised / pressed bevel (buttons)

Same Mac chrome as other raised actions:

```text
Raised (idle / hover):
  ┌─ black pad bottom+right 1.5 ─┐
  │ ┌─ white pad top+left 1.5 ─┐ │
  │ │     gray face + ▴/▾      │ │
  │ └──────────────────────────┘ │
  └──────────────────────────────┘

Pressed:
  swap white ↔ black pads
```

In iced: nest padding containers, or a `Bevel` helper shared with other chrome.

---

## 4. Interaction

| Input | Behavior |
|---|---|
| Click **up** | `value + step`, clamp to `[min, max]`, emit (default `step = 1`) |
| Click **down** | `value - step`, clamp, emit |
| Up disabled when | `value >= max` |
| Down disabled when | `value <= min` |
| Whole control disabled | both buttons + field inert, opacity 0.5 |
| Focus value field | enter edit mode with current formatted text |
| Type + Enter / blur | parse float; invalid → revert; else clamp+snap to step and commit |
| Escape in field | revert text, end edit |
| ArrowUp / ArrowDown in field | nudge by **display precision** (same helper as horizontal slider value box); commit |
| Button tab order | buttons are mouse affordances (`tabIndex` skip); keyboard uses the text field arrows |

Optional: light haptic / tick on successful step (preference-gated in the original app).

### Clamp + snap

```rust
fn clamp_and_snap(raw: f32, min: f32, max: f32, step: f32) -> f32 {
    let c = raw.clamp(min, max);
    if step <= 0.0 { return c; }
    ((c / step).round() * step).clamp(min, max)
}
```

### Step from buttons

```rust
fn step_by(value: f32, direction: f32, step: f32, min: f32, max: f32) -> f32 {
    clamp_and_snap(value + direction * step, min, max, step)
}
// up: direction = +1.0 ; down: direction = -1.0
```

If result equals current value (already at end), do nothing (no redundant emit).

---

## 5. Layout in a form row

Typical pairing:

```text
size   [▴32▾]  ×  [▴32▾]
pad    [▴ 0▾]
```

| Piece | Spec |
|---|---|
| Row | horizontal, align center/top |
| Caption | ~13–14px, lowercase ok (`size`, `pad`) |
| Separator | `×` between width and height spins |
| Spins | inline, width 52 each |

---

## 6. iced 0.14 notes

1. Build as a small column widget: `button` / `mouse_area` up → `text_input` → `button` down.
2. Style buttons with raised bevel helper; value with white + black 1.5 border, radius 0.
3. Embed the arrow SVG (or PNG); rotate 180° for up.
4. Do **not** use a vertical iced `slider` track for this look — that is a different control.
5. Keep width **52**, heights **20 / 24 / 20** exact so rows of spins align.

### Done when

- Looks like a gray Mac stepper: raised chevrons, white centered integer field.
- Width 52, no rounded corners, no lilac button fills.
- Up/down clamp at ends; typing commits on blur/Enter.
