# Retro Mac OS UI — iced 0.14 design handoff

Paste this into the Rust image-processing app. Target: **iced 0.14**. Goal: the same chrome as Dither Yuki — System-7-ish gray panels, hard borders, two-color bevels, zero radius. Not modern Material / Fluent / “nice rounded AI UI.”

Do **not** invent dithering algorithms from this doc. This is look-and-feel only.

---

## 1. Non-negotiables

| Rule | Spec |
|---|---|
| Panel / window fill | `#CDCDCD` |
| Canvas / list well | `#999999` |
| Text / field face | `#FFFFFF` |
| Ink | `#000000` |
| Secondary labels | `#555555` |
| Accent (hover, check, selection bar) | `#8181FF` only — never as page theme |
| Corner radius | **0 everywhere** |
| Border thickness | **1.5 px** |
| Soft blur shadows | **forbidden** |
| Menu “shadow” | hard offset `+2,+2`, black @ 30% alpha |
| Font | heavy Chicago-like sans (GranaPadano / Geneva / similar), weight ~800 |
| UI text size | 14 (titlebar title, menus, rows); labels 12–13; layer names 18 |
| Titlebar height | **20** |
| Footer strip height | **22** |
| List row height | **35** |
| Field / dropdown / small button height | **20** |
| Raised action button height | **30** (in-panel); footer icon buttons **20** wide × full footer height |

---

## 2. Palette (Rust)

```rust
use iced::Color;

pub mod ui {
    use iced::Color;

    pub const GRAY: Color = Color::from_rgb(0.804, 0.804, 0.804);       // #CDCDCD
    pub const DARK_GRAY: Color = Color::from_rgb(0.600, 0.600, 0.600);  // #999999
    pub const LABEL: Color = Color::from_rgb(0.333, 0.333, 0.333);      // #555555
    pub const BLACK: Color = Color::BLACK;
    pub const WHITE: Color = Color::WHITE;
    pub const PRIMARY: Color = Color::from_rgb(0.506, 0.506, 1.0);      // #8181FF

    pub const BORDER_W: f32 = 1.5;
    pub const RADIUS: f32 = 0.0;

    pub const TITLEBAR_H: f32 = 20.0;
    pub const FOOTER_H: f32 = 22.0;
    pub const ROW_H: f32 = 35.0;
    pub const FIELD_H: f32 = 20.0;
    pub const CTRL_ICON: f32 = 14.0; // titlebar close/min/zoom/square
}
```

Put these in a shared `theme` / `chrome` module. Style closures should read from here, not from `Theme::extended_palette()` defaults (those look modern).

---

## 3. The border / bevel system (critical)

iced’s `Border` is **one** color on all four sides. Our chrome needs **two** colors:

| Edge | Raised control | Pressed control | Sunken field |
|---|---|---|---|
| Top + Left | **white** | **black** | **black** |
| Bottom + Right | **black** | **white** | **white** |
| Face fill | gray `#CDCDCD` | gray | white `#FFF` |

Window **outer frame** is a single flat border: black, 1.5px, radius 0 (not a bevel).

### How to implement in iced (nested padding trick)

Raised (default buttons, layer cells, action buttons):

```text
┌─ black pad bottom+right 1.5 ─────────────────┐
│ ┌─ white pad top+left 1.5 ─────────────────┐ │
│ │  face (#CDCDCD) + content                │ │
│ └──────────────────────────────────────────┘ │
└──────────────────────────────────────────────┘
```

```rust
use iced::widget::{container, Column, Row};
use iced::{Element, Length, Padding};

/// Raised Mac bevel around `content`.
fn raised<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let face = container(content.into())
        .width(Length::Fill)
        .style(|_| container::Style {
            background: Some(ui::GRAY.into()),
            text_color: Some(ui::BLACK),
            border: iced::Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: ui::RADIUS.into(),
            },
            ..Default::default()
        });

    let light = container(face)
        .padding(Padding {
            top: ui::BORDER_W,
            right: 0.0,
            bottom: 0.0,
            left: ui::BORDER_W,
        })
        .style(|_| container::Style {
            background: Some(ui::WHITE.into()),
            ..Default::default()
        });

    container(light)
        .padding(Padding {
            top: 0.0,
            right: ui::BORDER_W,
            bottom: ui::BORDER_W,
            left: 0.0,
        })
        .style(|_| container::Style {
            background: Some(ui::BLACK.into()),
            ..Default::default()
        })
        .into()
}
```

Pressed = **swap** white/black padding sides.

Sunken field (text inputs, dropdown face, selected layer name):

```text
┌─ white pad bottom+right ─────────────────────┐
│ ┌─ black pad top+left ─────────────────────┐ │
│ │  face (#FFFFFF) + text                   │ │
│ └──────────────────────────────────────────┘ │
└──────────────────────────────────────────────┘
```

Same nest, colors inverted, face = `WHITE`.

### Flat black frame (windows, menus, tracks)

```rust
fn framed_gray<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    container(content.into())
        .style(|_| container::Style {
            background: Some(ui::GRAY.into()),
            border: iced::Border {
                color: ui::BLACK,
                width: ui::BORDER_W,
                radius: ui::RADIUS.into(),
            },
            ..Default::default()
        })
        .into()
}
```

### Hard menu offset (not blur)

If you need a drop shadow under menus/popovers: draw a second rectangle behind, offset `(2.0, 2.0)`, color `Color::from_rgba(0.0, 0.0, 0.0, 0.3)`, **or** nest a black/transparent pad. Never use iced `Shadow` blur.

### Titlebar context menu bevel (special)

Menus from the titlebar square use an asymmetric outer bevel:

- Top + Left: black 1.5  
- Right + Bottom: white 1.5  
- Plus hard `2px` offset shadow  

Regular dropdown menus use a flat black 1.5 frame + hard offset instead.

---

## 4. Window anatomy (header → body → footer)

Every tool window is the same skeleton:

```text
┌─────────────────────────────────────────────┐  ← outer black 1.5 frame
│ [controls] ═══ Title ═══ [controls]         │  ← titlebar 20px, gray, bottom black rule
├─────────────────────────────────────────────┤
│                                             │
│                 body                        │  ← gray #CDCDCD (or #999 list well)
│                                             │
├─────────────────────────────────────────────┤
│                              [ico][ico]     │  ← optional footer 22px
└─────────────────────────────────────────────┘
```

### 4.1 Titlebar (all internal windows)

Full header spec (docked / floating / dialog, ridge math, SVGs, panel menu):

**`docs/WINDOW_TITLEBAR.md`**

Summary: height **20**, fill `#CDCDCD`, bottom black 1.5 only, pad `0 3`, gap `2`, title 14/800, **four** ridge lines in 14px bands, controls **14×14**. Not the OS app titlebar.

### 4.2 Body

- Default fill `#CDCDCD`.
- Content padding for settings panels: **10** on sides (and top).
- List wells (layers list): fill `#999`, padding ~3–5, row gap **3**.
- When the window is already inside a framed host, do **not** double-draw the outer black frame on the inner root.

### 4.3 Footer (Layers / Preview status)

| Piece | Spec |
|---|---|
| Height | 22 |
| Fill | `#CDCDCD` |
| Top edge | black 1.5 rule |
| Icon buttons | width 20, full height, **no** bevel; flat gray |
| Hover / active on footer buttons | fill `#8181FF`, text/icon white |
| Disabled | opacity 0.4 |

Preview footer is a **segmented strip**: cells separated by black 1.5 vertical rules; zoom cluster centered (`−` | white value field | `+`); meta on the left; tools on the right.

---

## 5. Individual window looks

### 5.1 Layers-style window

Exact padding, row cells, opacity popup, footer — full handoff:

**`docs/WINDOW_LAYERS.md`**

Summary: titlebar 20 → controls 40 (pad 0 5) → list well `#999` (pad 3 5, gap 3, rows 35) → footer 22. Selected name cell sunken; drop line 2px `#8181FF`.

### 5.2 Effects-style window

Full chooser cards + settings layout:

**`docs/WINDOW_EFFECTS.md`**

Summary: chooser cards 35px (icon 35 + label, width `100%−20`, gap 6, list pad 12 0); settings body pad `10 10 0`, stack gap 10; pattern buttons h 30 at bottom of scroll.

### 5.3 Preview / canvas window

- Center canvas sits on `#999` gutter.
- Image: contain, nearest-neighbor / pixelated when zoomed.
- Footer 22 as segmented status/zoom/tools (see §4.3).
- Soft-proof / popover panels: gray fill, black 1.5 frame, padding 10, hard 2px offset shadow, min width ~240.
- Undocked placeholder: `#444` fill, `#999` text, one raised “return” button height 32.

### 5.4 Floating shell

Full-viewport column: outer black frame + titlebar + content. Content uses stacking isolation so canvas does not steal titlebar hits. Near-dock affinity: inset double ring (black then `#8181FF`).

---

## 6. Buttons — what they look like

You need **four** button languages. Do not collapse them into one iced `button::primary`.

### A. Raised chrome button (most panel actions)

- Face `#CDCDCD`
- Two-color **raised** bevel (§3)
- Text black, 14 (or icon monochrome)
- Height 30 in forms; can be 20 for compact chips
- Hover: face stays gray family (slightly `#CDCDCD` / same); optional lighten — **not** primary fill
- Pressed: **pressed** bevel (swap edges)
- Disabled: opacity 0.45–0.5

### B. Footer / strip chrome button

- Flat, no bevel
- Face `#CDCDCD`, black dividers between neighbors
- Hover + active: face `#8181FF`, content white
- Used for: zoom ±, fit, view mode, soft proof, layers +/trash

### C. Titlebar icon button

- 14×14, transparent face, glyph only
- Active: opacity 0.7
- No bevel, no primary fill

### D. Menu item (pseudo-button)

- Height 22, pad L/R 12
- Idle: transparent on gray menu
- Hover / selected: face **black**, text **white**
- No radius, no shadow on the item itself

### Checkbox / radio (not system native look)

- Size 14×14
- Checkbox: square, black 1.5 border, gray face; checked → `#8181FF` inner 7×7 block  
- Radio: circle border; checked → `#8181FF` ~3px radius dot  
- No Apple/Windows checkmark glyph

---

## 7. Inputs

### Text / number field

- Height **20**
- Face **white**
- Prefer **sunken** two-color bevel; acceptable fallback: flat black 1.5 border on white (still radius 0)
- Text black, ~13–14
- Focus: **no** glow / no purple ring — keep the same border
- Disabled: opacity 0.5

Compact value boxes (slider readout): **36×18**, white, black border, optional 1px dark-gray top-left inner highlight, text centered 12.

### Dropdown + retro slider + vertical spin

Full control handoffs (copy into the Rust app as needed):

- **`docs/CONTROLS_DROPDOWN_SLIDER.md`** — dropdown.
- **`docs/CONTROLS_HORIZONTAL_SLIDER.md`** — horizontal slider (carriage fit, value box).
- **`docs/CONTROLS_VERTICAL_SPIN.md`** — vertical spin (▴ / value / ▾), width 52, heights 20/24/20.
- **`docs/CONTROLS_SCROLLBAR.md`** — 13px track, beveled gray thumb, content gutters.

Short reminder:

- Dropdown: sunken white face + raised 20×20 arrow; overlay menu with black/white invert rows; hard 2px shadow.
- Horizontal slider: 6px `#999` track + 16×35 lilac carriage + 36×18 value box; end-pad math (8px center inset).
- Vertical spin: raised chevron buttons + white centered integer field — **not** a vertical track.
- Scrollbar: 13px `#999` rail, thumb `#CDCDCD` with white/black bevel; content pad-right ≈ 13.

---

## 8. Titlebar / dropdown icon SVGs

**Square (14×14)**

```svg
<svg width="14" height="14" viewBox="0 0 14 14" fill="none" xmlns="http://www.w3.org/2000/svg">
  <rect x="0.75" y="0.75" width="12.5" height="12.5" stroke="black" stroke-width="1.5"/>
  <path d="M10 4V10H4" stroke="white" stroke-width="1.5"/>
  <path d="M4 10.75V4H10.75" stroke="black" stroke-width="1.5"/>
</svg>
```

**Close**

```svg
<svg width="14" height="14" viewBox="0 0 14 14" fill="none" xmlns="http://www.w3.org/2000/svg">
  <path d="M3.5 3.5L7 7L10.5 10.5" stroke="black" stroke-width="2"/>
  <path d="M10.5 3.5L7 7L3.5 10.5" stroke="black" stroke-width="2"/>
  <rect x="0.75" y="0.75" width="12.5" height="12.5" stroke="black" stroke-width="1.5"/>
</svg>
```

**Minimize**

```svg
<svg width="14" height="14" viewBox="0 0 14 14" fill="none" xmlns="http://www.w3.org/2000/svg">
  <rect x="0.75" y="0.75" width="12.5" height="12.5" stroke="black" stroke-width="1.5"/>
  <path d="M3.1 7H11.1" stroke="black" stroke-width="2"/>
</svg>
```

**Dropdown arrow**

```svg
<svg width="22" height="20" viewBox="0 0 22 20" fill="none" xmlns="http://www.w3.org/2000/svg">
  <path d="M13 14H11V12H13V14ZM11 12H9V10H11V12ZM15 12H13V10H15V12ZM9 10H7V8H9V10ZM17 10H15V8H17V10ZM7 8H5V6H7V8ZM19 8H17V6H19V8Z" fill="black"/>
</svg>
```

---

## 9. iced 0.14 wiring notes

1. Build a `chrome` module: colors, `raised`, `pressed`, `sunken`, `framed` helpers returning `Element`.
2. Prefer `container` + nested padding for bevels; use `button` only for hit-testing, with transparent/flat style that wraps a bevel face, **or** style the button face flat and put bevel in an outer container.
3. `button::Style` / `container::Style`: always `radius: 0.0`, `shadow: Default` (no blur). Set `snap: true` if the `crisp` feature fits pixel UI.
4. Replace default `Theme` look — do not call `button::primary` / `container::rounded_box` / `bordered_box` (they are rounded + modern palette).
5. Custom widgets worth writing early: `Titlebar`, `Bevel`, `RetroSlider`, `Dropdown`. Everything else composes from those.
6. Menubar strip if present: height **22**, same gray language.
7. App/canvas gutter behind panels: `#999`.

Example button style skeleton (face only — wrap with `raised()` for real bevel):

```rust
fn strip_button(status: button::Status) -> button::Style {
    let (bg, text) = match status {
        button::Status::Hovered | button::Status::Pressed => (ui::PRIMARY, ui::WHITE),
        button::Status::Disabled => (ui::GRAY, Color::from_rgba(0.0, 0.0, 0.0, 0.4)),
        _ => (ui::GRAY, ui::BLACK),
    };
    button::Style {
        background: Some(bg.into()),
        text_color: text,
        border: iced::Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 0.0.into(),
        },
        shadow: iced::Shadow::default(),
        snap: true,
    }
}
```

---

## 10. Agent build order

1. Palette constants + `raised` / `pressed` / `sunken` / `framed` helpers.  
2. `Titlebar` (20px, ridges, docked vs floating controls, bottom black rule).  
3. Framed panel shell + footer strip.  
4. Raised button + footer strip button + menu item hover invert.  
5. Sunken text input + value box.  
6. Dropdown (sunken face + raised arrow + invert menu).  
7. Retro slider (6px track + carriage asset + value box).  
8. Compose Layers-like and Effects-like panels from the above.  
9. Preview-like canvas + segmented footer.

### Done when

- Windows read as gray Mac panels with black frames and a 20px ridged titlebar.  
- Buttons either show **white/black bevels** or footer **lilac hover** — never soft rounded CTA pills.  
- Inputs are white and sunken; dropdowns match; sliders use the lilac carriage.  
- No rounded corners, no blur shadows, no purple page background.

### Out of scope

Dither / image algorithms, GPU pipelines, file formats — implement product features separately; restyle their controls with this chrome.
