# SourceCritic brand

Independent editorial critic scores — calibrated, not cheerled. Restrained art deco: stepped shield, brass gauge at center, warm paper, deep wine chrome.

## Mark

Stepped burgundy shield with warm-white **SC**, topped by a small semicircular brass gauge whose needle points to center (balanced / calibrated score). Thin brass outline and fine chevron lines.

| Asset | Use |
| --- | --- |
| `assets/brand/mark.svg` | Full-color burgundy + brass mark |
| `assets/brand/mark-mono.svg` | `currentColor` / watermarks |
| `assets/brand/mark-on-dark.svg` | Shield on deep wine |
| `assets/brand/lockup.svg` | Horizontal (wordmark inherits `currentColor`) |
| `assets/brand/lockup-on-light.svg` | Burgundy wordmark on warm white |
| `assets/brand/lockup-on-dark.svg` | Warm-white wordmark on wine |
| `assets/brand/lockup-stacked.svg` | Mark above wordmark |
| `assets/brand/brand-board.jpg` | Identity board poster |
| `static/favicon.svg` | App icon / tab (shield + SC, legible at 16px) |

**Minimum sizes:** mark 16×16 CSS px; header lockup ~40px tall (simplified shield, no fine lines); clear space ≈⅛ mark height.

**Favicon fallback:** gauge needle alone if SC becomes illegible.

## Wordmark

Libre Bodoni (condensed high-contrast deco serif). Single-color **SourceCritic** — burgundy `#782D4D` on light, warm white `#F8F5F2` on deep wine. Tagline when needed: *Calibrated criticism*.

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

Layers: warm page → white panel → wine chrome. Depth from surfaces, not glow or shadow stacks.

## Contrast (WCAG)

| Pair | Ratio |
| --- | ---: |
| Charcoal on warm white | 13.9:1 |
| Charcoal on panel | 15.1:1 |
| Muted `#6B5C64` on warm white | 5.8:1 |
| Burgundy on warm white / panel | 8.5:1 / 9.2:1 |
| Warm white on deep wine | 14.0:1 |
| Brass on warm white | ~3.4:1 (ornament only — never body text) |

## Type

| Token | Use |
| --- | --- |
| `--font-serif` (Libre Bodoni) | Display, headings, wordmark |
| `--font-sans` (IBM Plex Sans) | UI, tables, metadata |
| `--font-score` (Libre Bodoni) | Large serif score numerals — brand signature |
| `--font-mono` (IBM Plex Mono) | Code / technical |

## Score badges

- **Established:** large serif numeral inside a brass art-deco frame with small fan ornaments on the sides; cream fill, charcoal ink.
- **Provisional:** same frame outlined only, lighter weight, small uppercase `PROVISIONAL` label.

No neon, glow, grunge, controller icons, or dark cyberpunk fields.
