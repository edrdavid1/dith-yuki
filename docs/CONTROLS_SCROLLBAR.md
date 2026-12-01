# Scrollbar — exact look handoff

Retro Mac OS scrollbar used across Layers, Effect, Color Lab, dialogs, and dropdown menus. Implemented with **SimpleBar**, restyled — **not** the native OS scrollbar.

No up/down arrow buttons at the ends. Only a **track** + **thumb (caret)**.

All sizes in **px**. Border width **1.5**. Radius **0** everywhere.

| Role | Color |
|---|---|
| Track (gutter behind thumb) | `#999999` |
| Thumb face | `#CDCDCD` |
| Thumb bevel light | `#FFFFFF` (top + left) |
| Thumb bevel dark | `#000000` (bottom + right) |
| Track edge | `#000000` (left border on vertical track) |

---

## 1. Anatomy

```text
 content area                    │ track 13 wide
                                 │┌──┐
  …rows / settings…              ││▓▓│  ← thumb (gray + raised bevel)
                                 ││▓▓│
                                 ││  │  ← track fill #999
                                 ││  │
                                 │└──┘
                                 ↑
                          black 1.5 on track’s LEFT edge
```

Vertical scrollbar sits on the **right** edge of the scroll host (`right: 0`).  
Horizontal scrollbar (rare) sits on the **bottom** (`bottom: 0`), height **13**.

---

## 2. Track (rail)

### Vertical

| Spec | Value |
|---|---|
| Width | **13** |
| Position | absolute; **`right: 0`**; top→bottom of scroll host |
| Fill | `#999999` |
| Radius | **0** |
| Border | **`border-left: 1.5 solid #000`** only (no other sides in the theme override) |
| Overflow | hidden (thumb bevel must be drawn *inside* the thumb, not as outer shadow) |
| Pointer | track receives drag when interacting (SimpleBar enables pointer-events while dragging) |

### Horizontal

| Spec | Value |
|---|---|
| Height | **13** |
| Position | `bottom: 0`, spans left→right |
| Same fill / radius / chrome language | as vertical |

There are **no** 14×14 arrow wells at the ends.

---

## 3. Thumb / caret (the draggable piece)

SimpleBar draws the visible caret as `.simplebar-scrollbar::before`.

| Spec | Value |
|---|---|
| Face | `#CDCDCD` |
| Radius | **0** |
| Opacity | **1** always when present (no fade-to-invisible idle state) |
| Inset from scrollbar element | **0** on all sides (`top/right/bottom/left: 0`) — fills the thumb box edge-to-edge |
| Box-sizing | border-box |

### Bevel borders (two-color — critical)

Drawn as **borders on the thumb face** (not box-shadow), so they stay visible inside the track’s `overflow: hidden`:

| Edge | Color | Width |
|---|---|---|
| Top | white `#FFF` | **1.5** |
| Left | white `#FFF` | **1.5** |
| Bottom | black `#000` | **1.5** |
| Right | black `#000` | **1.5** |

That is the same **raised** Mac bevel as buttons: light top-left, dark bottom-right.

```text
┌─ white 1.5 ─────────────┐
│ gray #CDCDCD thumb face │
│                         │
└───────────── black 1.5 ─┘
```

### Size behavior

| Spec | Value |
|---|---|
| Width (vertical bar) | fills the **13** track (minus nothing — flush; bevel is inside via border-box) |
| Height | proportional to visible fraction of content (SimpleBar) |
| Min height | **10** (SimpleBar default `min-height` on `.simplebar-scrollbar`) |
| Horizontal thumb min width | **10** |

Thumb length grows/shrinks with content; it is not a fixed 16×35 “carriage” (that glyph is only for sliders).

---

## 4. Content gutter (indent so content clears the bar)

Native scrollbars steal layout differently. Here the custom track overlays the right edge, so scrollable panels **pad the content** so text/rows don’t sit under the 13px rail.

### Canonical gutter (most panels)

| Context | Content `padding-right` when scrollable |
|---|---|
| Layers list | **13** |
| Effect settings / chooser | **13** (**always**, even if not overflowing — avoids Curves layout flicker) |
| Color Lab main scroll | **13** |
| Color Lab colors list | **13** |
| Help license block | **13** |

Rule of thumb: **gutter = track width = 13**. Content ends, then 13px reserved, track paints in that strip.

```text
|←—— content ——→|← 13 →|
                │track │
```

### Exceptions (still same thumb look)

| Context | `padding-right` |
|---|---|
| Preferences | **16** |
| Pattern Manager list | **28** |
| Palette Manager list | (keeps labels clear of track — follow that panel’s CSS; same 13px track chrome) |

Dropdown menus: SimpleBar with **`max-height: 220`**; menu width = field width; thumb/track same theme.

---

## 5. Visibility / interaction

| Behavior | Spec |
|---|---|
| Idle visibility | Thumb stays **fully opaque** (theme forces `opacity: 1` on `::before` and on `.simplebar-visible`) — not the default SimpleBar fade |
| Drag | Entire UI may set `user-select: none` while dragging (SimpleBar) |
| Native scrollbar | Hidden on the content wrapper (`scrollbar-width: none` / webkit display none) — only the custom track shows |
| Hover style | No separate hover fill in theme — thumb stays gray + bevel |

---

## 6. CSS equivalent (canonical theme)

This is the production override (conceptual — paste into iced as drawing rules):

```css
/* Track */
.simplebar-track {
  background: #999;
  border-radius: 0;
  border-left: 1.5px solid #000;
}
.simplebar-track.simplebar-vertical {
  width: 13px;
  right: 0;
}
.simplebar-track.simplebar-horizontal {
  height: 13px;
  bottom: 0;
}

/* Thumb face + raised bevel */
.simplebar-scrollbar::before {
  background: #CDCDCD;
  border-radius: 0;
  opacity: 1;
  box-sizing: border-box;
  left: 0; right: 0; top: 0; bottom: 0;
  border-top: 1.5px solid #FFF;
  border-left: 1.5px solid #FFF;
  border-bottom: 1.5px solid #000;
  border-right: 1.5px solid #000;
}
```

Default SimpleBar insets (`left/right/top/bottom: 2` + rounded pill) are **removed** by this theme.

---

## 7. iced / custom rebuild notes

1. Reserve a **13px** strip on the right of scroll views.  
2. Fill strip with `#999`; draw **1.5** black on the strip’s **left** edge.  
3. Thumb = gray `#CDCDCD` rect, radius 0, with white top/left and black bottom/right borders 1.5 (or nested bevel).  
4. Thumb width ≈ full 13px strip; height = `viewport/content * track_inner_height`, min ~10.  
5. Always-opaque thumb; no soft shadow; no rounded capsule.  
6. For Effect settings, keep content pad-right **13** even when content fits (stable width).  
7. Do not add Mac System-7 arrow buttons unless you deliberately extend the design — this app’s bar is track + thumb only.

### Done when

A Layers/Effect list shows a **13px** `#999` rail with a raised gray thumb (white/black bevel), content indented ~13 so rows clear the bar, and no native overlay scrollbar.
