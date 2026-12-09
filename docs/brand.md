# SourceCritic brand

Calibrated critic scores — editorial serif voice, wine-and-warm-white palette, gauge mark.

## Mark

The symbol is an open **score ring** with a 12 o’clock reference tick and a needle nudged clockwise to the **adjusted** value. It stands alone at favicon and avatar sizes.

| Asset | Use |
| --- | --- |
| `assets/brand/mark.svg` | Full-color mark (burgundy on transparent) |
| `assets/brand/mark-mono.svg` | One-color / `currentColor` (watermarks, dark UI) |
| `assets/brand/lockup.svg` | Mark + wordmark, horizontal |

**Minimum sizes**

- Mark alone: **16×16** CSS px (favicon); prefer 24×24+ in UI
- Lockup: **120×18** CSS px (header uses ~1.55rem height)
- Clear space: ~⅛ of the mark’s height on all sides

**Don’t** restretch the mark, recolor “Critic” to mid-rose on mid-rose, or place the lockup on busy cover art without a scrim.

## Wordmark

IBM Plex Serif 600, slight negative tracking. **Source** inherits the surface ink; **Critic** uses accent on light surfaces and `--on-band-accent` on the deep-wine band.

## Palette

| Token | Hex | Role |
| --- | --- | --- |
| `--bg` | `#F8F5F2` | Page background |
| `--panel` | `#FFFFFF` | Cards / main column |
| `--band` | `#351F2B` | Header & footer |
| `--ink` / `--text-body` | `#29252A` | Body text |
| `--muted` | `#6B5C64` | Secondary text |
| `--accent` | `#782D4D` | Links, scores, emphasis |
| `--accent-soft` | `#F3E8EC` | Soft accent fills |
| `--line` | `#D9CDD2` | Rules / soft fills |
| `--on-band` | `#F8F5F2` | Text on deep wine |
| `--on-band-accent` | `#D9CDD2` | “Critic” / links on band |

Three visible layers: warm page → white panel → wine chrome.

## Contrast (WCAG)

| Pair | Ratio | Notes |
| --- | --- | --- |
| Charcoal `#29252A` on warm white `#F8F5F2` | **13.9:1** | Body AA ✓ |
| Charcoal on panel `#FFFFFF` | **15.1:1** | Body AA ✓ |
| Muted `#6B5C64` on warm white | **5.8:1** | Body AA ✓ |
| Muted on panel | **6.3:1** | Body AA ✓ |
| Burgundy `#782D4D` on warm white | **8.5:1** | Body AA ✓ |
| Burgundy on panel | **9.2:1** | Body AA ✓ |
| Warm white on deep wine `#351F2B` | **14.0:1** | Header/footer AA ✓ |
| Muted rose `#D9CDD2` on deep wine | **9.9:1** | Links / “Critic” on band AA ✓ |
| Warm white on burgundy (buttons) | **8.5:1** | AA ✓ |

Avoid light text on mid-rose (`--accent-mid` / `--line`) backgrounds.

## Type scale

| Token | Size | Typical use |
| --- | --- | --- |
| `--fs-h1` | 1.85rem | `.page` |
| `--fs-h2` | 1.15rem | Section headings |
| `--fs-h3` | 1.05rem | List titles |
| `--fs-body` | 1rem | Body |
| `--fs-small` | 0.88rem | Crumbs, meta |
| `--fs-score` | 1.8rem | Score numerals |

Families: `--font-serif`, `--font-sans`, `--font-mono`. Score size uses `--fs-score`; `--font-score` (Mono / tabular Sans) is reserved for a later score-badge pass.

## Chrome

- Header & footer: deep wine, warm-white type
- `theme-color`: `#351F2B`
- Favicon / apple-touch / default OG: mark (and lockup + tagline *Critic scores, calibrated.* on OG) on deep wine
