# SourceCritic brand

Independent editorial critic scores — calibrated, not cheerled. Restrained art deco wordmark: high-contrast Didone paths, brass rule and fan, warm paper, deep wine chrome.

## Canonical assets

Source files live in `assets/brand/sourcecritic-logo/` (generated wordmark). Deploy copies:

| Asset | Use |
| --- | --- |
| `assets/brand/lockup.svg` | Header (`currentColor` letters + brass; fan/dots = `.brand-deco`, hidden &lt;480px) |
| `assets/brand/lockup-on-dark.svg` | Warm-white letters on wine |
| `assets/brand/lockup-on-light.svg` | Burgundy letters on warm white |
| `assets/brand/lockup-compact-on-dark.svg` | Dark without fan/dots |
| `assets/brand/lockup-stacked.svg` | Splash / print |
| `assets/brand/sourcecritic-logo/` | Canonical generated pack (SVG + favicon rasters) |
| `static/favicon.svg` | Tab icon (enlarged S + brass rule) |
| `static/favicon.ico` | 16 + 32 + 48 fallback |
| `static/favicon-48.png` | 48×48 for search and bookmarks |
| `static/icon-192.png` | 192×192 home-screen / manifest |
| `static/apple-touch-icon.png` | 180×180 |
| `static/og-default.png` | Share card with the S mark and wordmark |

Legacy shield marks (`mark.svg`, `mark-mono.svg`, `mark-on-dark.svg`) remain for older references but are not used in the header.

**Header size:** ~36px tall CSS. Clear space ≈⅛ lockup height.

## Wordmark

Path-based all-caps **SOURCECRITIC** (no runtime font dependency). Leading **S** oversized vs the other caps. Thin aged-brass baseline rule with diamond ends; art-deco fan opening upward below the rule, flanked by two dots (hidden under 480px).

Colors: burgundy `#782D4D` on light, warm white `#F8F5F2` on deep wine. Ornaments always brass `#B08D57`. Tagline when needed: *Calibrated criticism*.

Accessibility: SVG `role="img"` `aria-label="SourceCritic"`, linked to `/`.

## Palette

| Token | Hex | Role |
| --- | --- | --- |
| `--accent` | `#782D4D` | Emblem, headings, buttons |
| `--band` | `#351F2B` | Header / footer / dark sections |
| `--bg` | `#F8F5F2` | Page |
| `--panel` | `#FFFFFF` | Content body / cards |
| `--brass` | `#B08D57` | Thin lines, ornaments, score frames (accents only) |
| `--line` | `#D9CDD2` | Soft rules / fills |
| `--ink` | `#29252A` | Body text |
| `--on-band` | `#F8F5F2` | Text on wine |
| `--on-band-accent` | `#D9CDD2` | Secondary on wine |

## Type

| Token | Use |
| --- | --- |
| `--font-serif` (Libre Bodoni) | Display, headings |
| `--font-sans` (IBM Plex Sans) | UI, tables, metadata |
| `--font-score` (Libre Bodoni) | Large serif score numerals |
| `--font-mono` (IBM Plex Mono) | Code / technical |

## Score badges

- **Established:** large serif numeral inside a brass art-deco frame with small fan ornaments on the sides; cream fill, charcoal ink.
- **Provisional:** same frame outlined only, lighter weight, small uppercase `PROVISIONAL` label.

No neon, glow, grunge, controller icons, or dark cyberpunk fields.
