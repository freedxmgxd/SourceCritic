# SourceCritic brand

Independent editorial critic scores — calibrated, not cheerled. Wine chrome, warm paper, gauge mark for adjustment. Live board: [/brand/](https://sourcecritic.com/brand/).

## Mark

Open **score ring** with a 12 o’clock reference tick and a needle nudged to the **adjusted** value.

| Asset | Use |
| --- | --- |
| `assets/brand/mark.svg` | Burgundy mark |
| `assets/brand/mark-mono.svg` | `currentColor` / watermarks |
| `assets/brand/mark-on-dark.svg` | Warm white on wine |
| `assets/brand/lockup.svg` | Horizontal (inherits color) |
| `assets/brand/lockup-on-light.svg` | Charcoal + burgundy Critic |
| `assets/brand/lockup-on-dark.svg` | Warm white + muted-rose Critic |
| `assets/brand/lockup-stacked.svg` | Mark above wordmark |
| `assets/brand/brand-board.jpg` | Identity board poster |

**Minimum sizes:** mark 16×16 CSS px; lockup ~120×18; clear space ≈⅛ mark height.

## Wordmark

IBM Plex Serif 600, slight negative tracking. **Source** = surface ink; **Critic** = accent (or `--on-band-accent` on wine).

## Palette

| Token | Hex | Role |
| --- | --- | --- |
| `--accent` | `#782D4D` | Logo, buttons, established scores |
| `--band` | `#351F2B` | Header / footer |
| `--bg` | `#F8F5F2` | Page |
| `--panel` | `#FFFFFF` | Cards / main column |
| `--line` | `#D9CDD2` | Rules / soft fills |
| `--ink` | `#29252A` | Body text |
| `--on-band` | `#F8F5F2` | Text on wine |
| `--on-band-accent` | `#D9CDD2` | Critic / links on wine |

Layers: warm page → white panel → wine chrome.

## Contrast (WCAG)

| Pair | Ratio |
| --- | ---: |
| Charcoal on warm white | 13.9:1 |
| Charcoal on panel | 15.1:1 |
| Muted `#6B5C64` on warm white | 5.8:1 |
| Burgundy on warm white / panel | 8.5:1 / 9.2:1 |
| Warm white on deep wine | 14.0:1 |
| Muted rose on deep wine | 9.9:1 |

## Type

| Token | Use |
| --- | --- |
| `--font-serif` / `--fs-h1…h3` | Headings, wordmark |
| `--font-sans` / `--fs-body` / `--fs-small` | UI |
| `--font-score` / `--fs-score` | Bold tabular score numerals |

## Score badges

- **Established:** solid burgundy fill, warm-white Mono numerals, strong weight.
- **Provisional:** outlined burgundy, lighter weight, small outlined `provisional` label; hero uses `:has([data-provisional="1"])`.
