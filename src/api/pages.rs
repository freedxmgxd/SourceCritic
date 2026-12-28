//! HTML pages. Each URL returns a finished document.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path as FsPath;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse};
use serde::Deserialize;

use super::{AppState, lock};
use crate::db::{GameView, OutletView, RecentReviewView, ReviewView};
use crate::SITE_URL;

const CSS: &str = r#"
:root {
  --bg: #F8F5F2;
  --bg-deep: #EFEAE6;
  --ink: #29252A;
  --muted: #6B5C64;
  --line: #D9CDD2;
  --panel: #FFFFFF;
  --accent: #782D4D;
  --accent-soft: #F3E8EC;
  --accent-mid: #E4D5DB;
  --band: #351F2B;
  --brass: #B08D57;
  --brass-soft: color-mix(in srgb, var(--brass) 40%, transparent);
  --rose: #D9CDD2;
  --on-band: #F8F5F2;
  --on-band-muted: color-mix(in srgb, var(--on-band) 80%, transparent);
  --on-band-accent: #D9CDD2;
  --danger: #c2410c;
  --cmp-high: #782D4D;
  --cmp-low: #c24747;
  --code-bg: #351F2B;
  --code-ink: #F8F5F2;
  --surface-hover: #F3EEEF;
  --surface-muted: #F3EFED;
  --text-body: #29252A;
  --font-serif: "Libre Bodoni", "IBM Plex Serif", Georgia, serif;
  --font-sans: "IBM Plex Sans", "Segoe UI", sans-serif;
  --font-mono: "IBM Plex Mono", ui-monospace, monospace;
  --font-score: "Libre Bodoni", "IBM Plex Serif", Georgia, serif;
  --fs-h1: 1.85rem;
  --fs-h2: 1.15rem;
  --fs-h3: 1.05rem;
  --fs-body: 1rem;
  --fs-small: 0.88rem;
  --fs-score: 1.8rem;
  --lh-body: 1.55;
}

* { box-sizing: border-box; }

body {
  margin: 0;
  min-height: 100vh;
  color: var(--ink);
  font-family: var(--font-sans);
  font-size: var(--fs-body);
  line-height: var(--lh-body);
  background: var(--bg);
}

/* Shared centered width for header/footer inners and the page shell. */
.band-inner,
.page-shell {
  width: min(880px, calc(100% - 64px));
  margin-inline: auto;
  box-sizing: border-box;
}

main {
  width: 100%;
  margin: 28px 0 64px;
  padding: 28px 0 40px;
  background: transparent;
  border: 0;
  border-radius: 0;
  box-shadow: none;
}

header {
  position: relative;
  z-index: 40;
  width: 100%;
  margin: 0;
  padding: 14px 0 12px;
  background: var(--band);
  color: var(--on-band);
  border-bottom: 2px solid var(--brass);
  box-shadow: 0 1px 0 var(--brass);
  overflow: visible;
}

header .band-inner {
  display: flex;
  flex-direction: column;
  align-items: stretch;
  gap: 14px;
}

.header-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  min-width: 0;
}

.brand {
  display: inline-flex;
  align-items: center;
  text-decoration: none;
  color: var(--on-band);
  line-height: 0;
}

.brand-full {
  display: none;
  line-height: 0;
}
.brand-compact {
  display: inline-flex;
  line-height: 0;
}

.brand svg {
  display: block;
  width: auto;
}

.brand-full svg { height: 56px; }
.brand-compact svg { height: 40px; }

.brand:focus-visible {
  outline: 2px solid var(--brass);
  outline-offset: 3px;
}

.nav-toggle {
  display: none;
  appearance: none;
  flex: none;
  width: 40px;
  height: 40px;
  margin: 0;
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--brass);
  cursor: pointer;
}
.nav-toggle:focus-visible {
  outline: 2px solid var(--brass);
  outline-offset: 3px;
}
.nav-toggle-bars,
.nav-toggle-bars::before,
.nav-toggle-bars::after {
  display: block;
  width: 22px;
  height: 2px;
  margin: 0 auto;
  background: var(--brass);
  content: "";
}
.nav-toggle-bars {
  position: relative;
}
.nav-toggle-bars::before {
  position: absolute;
  top: -7px;
  left: 0;
}
.nav-toggle-bars::after {
  position: absolute;
  top: 7px;
  left: 0;
}

nav {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

nav a {
  padding: 7px 12px;
  border-radius: 999px;
  color: var(--muted);
  text-decoration: none;
  font-size: 0.92rem;
}

nav a:hover { color: var(--ink); background: var(--surface-hover); }

nav a[aria-current="page"] {
  color: var(--accent);
  background: var(--accent-soft);
  font-weight: 600;
}

.site-nav {
  display: flex;
  align-items: center;
  column-gap: 24px;
  row-gap: 8px;
  min-width: 0;
  overflow: visible;
}

.nav-group {
  display: flex;
  flex-wrap: nowrap;
  align-items: center;
  gap: 0 24px;
  min-width: 0;
  overflow: visible;
}

.nav-group + .nav-group {
  margin-left: 0;
  padding-left: 26px;
  position: relative;
}

.nav-group + .nav-group::before {
  content: "";
  position: absolute;
  left: 8px;
  top: 50%;
  width: 6px;
  height: 6px;
  background: var(--brass);
  transform: translateY(-50%) rotate(45deg);
}

.nav-drop { position: relative; overflow: visible; }

.nav-drop-toggle::after {
  content: "";
  display: inline-block;
  margin-left: 6px;
  border: 4px solid transparent;
  border-top-color: currentColor;
  border-bottom: 0;
  vertical-align: 2px;
}

.nav-drop::before {
  content: "";
  position: absolute;
  z-index: 49;
  left: 0;
  right: 0;
  top: 100%;
  height: 12px;
}

.nav-menu {
  display: none;
  position: absolute;
  z-index: 50;
  top: calc(100% + 8px);
  left: 0;
  width: max-content;
  max-width: min(560px, calc(100vw - 40px));
  max-height: min(70vh, 540px);
  overflow: auto;
  padding: 6px;
  background: var(--panel);
  border: 1px solid var(--line);
  border-radius: 14px;
  box-shadow: 0 16px 36px rgba(26, 18, 24, 0.12);
}

.nav-drop:hover .nav-menu,
.nav-drop:focus-within .nav-menu,
.nav-drop.open .nav-menu {
  display: block;
}

.nav-best {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 2px 8px;
  padding: 7px 8px;
  border-radius: 10px;
}

.nav-best + .nav-best { border-top: 1px solid var(--line); }

header .site-nav .nav-platform {
  flex: 0 0 11rem;
  padding: 2px 0;
  color: var(--ink);
  font-weight: 500;
  box-shadow: none;
}

header .site-nav .nav-years {
  display: flex;
  flex-wrap: wrap;
  gap: 2px;
  flex: 1 1 180px;
}

header .site-nav .nav-menu a {
  padding: 2px 7px;
  border-radius: 999px;
  color: var(--muted);
  font-weight: 500;
  box-shadow: none;
}

header .site-nav .nav-menu a:hover {
  color: var(--ink);
  background: var(--surface-hover);
}

header .site-nav .nav-menu a[aria-current="page"] {
  color: var(--accent);
  background: var(--accent-soft);
  box-shadow: none;
}

header .site-nav a {
  padding: 0 0 2px;
  border-radius: 0;
  background: none;
  color: var(--on-band-muted);
  font-size: 0.95rem;
  font-weight: 500;
  line-height: 1.3;
  white-space: nowrap;
}

header .site-nav a:hover {
  color: var(--on-band);
  background: none;
}

header .site-nav a:focus-visible {
  outline: 2px solid var(--brass);
  outline-offset: 3px;
  color: var(--on-band);
}

header .site-nav a[aria-current="page"] {
  color: var(--on-band);
  background: none;
  font-weight: 500;
  box-shadow: inset 0 -2px 0 var(--brass);
}

/* ≥1280: single row, full logo, nav on the right */
@media (min-width: 1280px) {
  .band-inner,
  .page-shell {
    width: min(1212px, calc(100% - 64px));
  }
  header {
    min-height: 88px;
    padding: 0;
  }
  header .band-inner {
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    min-height: 88px;
  }
  .header-bar { flex: none; }
  .brand-full { display: inline-flex; }
  .brand-compact { display: none !important; }
  .nav-toggle { display: none !important; }
  .site-nav {
    flex: 1 1 auto;
    align-self: stretch;
    justify-content: flex-end;
    flex-wrap: nowrap;
  }
  .nav-group { align-self: stretch; }
  /* Stretch so the absolute menu's top:100% clears the header band. */
  .nav-drop {
    display: flex;
    align-items: center;
    align-self: stretch;
  }
  .nav-menu {
    top: 100%;
    margin-top: 2px;
  }
}

/* 768–1279: two-row, compact logo, horizontal scroll nav */
@media (min-width: 768px) and (max-width: 1279px) {
  header {
    padding: 14px 0 12px;
  }
  header .band-inner {
    flex-direction: column;
    align-items: stretch;
    gap: 12px;
  }
  .brand-full { display: none !important; }
  .brand-compact { display: inline-flex; }
  .brand-compact svg { height: 40px; }
  .nav-toggle { display: none !important; }
  .site-nav {
    flex-wrap: nowrap;
    overflow-x: auto;
    overflow-y: visible;
    scrollbar-width: none;
    -ms-overflow-style: none;
  }
  .site-nav::-webkit-scrollbar { display: none; }
  /* Anchor the menu to header (not the diamond group's relative box). */
  .nav-group + .nav-group { position: static; }
  .nav-drop { position: static; }
  .nav-drop::before { display: none; }
  .nav-menu {
    left: auto;
    right: 0;
    top: 100%;
    margin-top: 2px;
  }
}

/* <768: compact logo + hamburger drawer */
@media (max-width: 767px) {
  header {
    padding: 10px 0 0;
  }
  header .band-inner {
    flex-direction: column;
    align-items: stretch;
    gap: 0;
  }
  .header-bar {
    padding-bottom: 10px;
  }
  .brand-full { display: none !important; }
  .brand-compact { display: inline-flex; }
  .brand-compact svg { height: 32px; }
  .nav-toggle { display: inline-flex; align-items: center; justify-content: center; }
  .site-nav {
    display: none;
    flex-direction: column;
    align-items: stretch;
    gap: 0;
    padding: 8px 0 14px;
    background: var(--band);
    overflow: visible;
  }
  header.is-nav-open .site-nav {
    display: flex;
  }
  .nav-group {
    flex-direction: column;
    align-items: stretch;
    flex-wrap: nowrap;
    gap: 10px;
    padding: 8px 0;
  }
  .nav-group + .nav-group {
    margin-left: 0;
    padding-left: 0;
    padding-top: 12px;
    border-top: 1px solid var(--brass);
  }
  .nav-group + .nav-group::before { display: none; }
  header .site-nav a {
    white-space: normal;
    padding: 4px 0;
  }
  .nav-drop { width: 100%; }
  .nav-menu {
    left: 0;
    right: 0;
    width: 100%;
    max-width: none;
  }
  header .site-nav .nav-platform { flex-basis: 100%; }
}

.page {
  margin: 28px 0 10px;
  font-family: var(--font-serif);
  font-size: var(--fs-h1);
  font-weight: 600;
  letter-spacing: -0.01em;
  line-height: 1.15;
  color: var(--accent);
}

.crumbs {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0;
  margin: 18px 0 0;
  padding: 0;
  list-style: none;
  color: var(--muted);
  font-size: var(--fs-small);
}

.crumbs li { display: inline; }

.crumbs a {
  padding: 0;
  border-radius: 0;
  background: none;
  color: var(--muted);
  font-size: var(--fs-small);
}

.crumbs a:hover { color: var(--accent); background: none; }

.crumbs [aria-current="page"] { color: var(--ink); }

.crumbs .sep { margin: 0 0.4em; color: var(--muted); }

.related { margin-top: 28px; }

.related h2 {
  margin: 0 0 10px;
  font-family: var(--font-serif);
  font-size: var(--fs-h2);
}

.lead, .muted {
  margin: 0 0 18px;
  color: var(--muted);
  max-width: 40rem;
}

.row {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 28px;
  padding: 14px 0;
  border-bottom: 1px solid var(--line);
  text-decoration: none;
  color: inherit;
}

/* `display: flex` above would otherwise override the hidden attribute. */
.row[hidden],
#game-empty[hidden] {
  display: none !important;
}

.row:first-of-type { border-top: 1px solid var(--line); }
.row:hover {
  background: color-mix(in srgb, var(--rose) 42%, var(--panel));
}
.row:hover > .score:not(.score-meta-num) {
  border-color: color-mix(in srgb, var(--brass) 55%, var(--ink));
  box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--brass) 70%, var(--ink));
}
.row .meta { display: flex; align-items: center; gap: 14px; min-width: 0; flex: 1; }
.row .title-block { flex: 1 1 auto; min-width: 0; }
.row .meta > span { min-width: 0; }
.row > span:first-child { min-width: 0; flex: 1 1 auto; }
#game-list .row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 72px;
  align-items: center;
  column-gap: 16px;
  padding-right: 12px;
}
#game-list .row > .meta { min-width: 0; max-width: 100%; }
#game-list .row > .score {
  grid-column: 2;
  grid-row: 1;
  justify-self: end;
  margin-left: 0;
}
#game-list .row > [data-score-display],
#game-list .row > [data-mean-display] {
  grid-column: 2;
  grid-row: 1;
  display: inline-flex;
  justify-content: center;
  align-items: baseline;
  justify-self: end;
  width: max-content;
  min-width: 3.4rem;
  max-width: none;
}
#game-list .row .score:not(.score-meta-num) { margin-left: 0; }
.row-rank {
  position: relative;
  flex: none;
  box-sizing: border-box;
  width: 40px;
  min-width: 40px;
  font-family: var(--font-serif);
  font-size: 28px;
  font-weight: 600;
  font-stretch: condensed;
  letter-spacing: -0.05em;
  line-height: 1;
  color: var(--brass);
  text-align: right;
  font-variant-numeric: tabular-nums;
}
.row-top {
  background: color-mix(in srgb, var(--rose) 55%, var(--panel));
}
.row-top:hover {
  background: color-mix(in srgb, var(--rose) 72%, var(--panel));
}
.row-top .row-rank::after {
  content: "";
  display: block;
  width: 16px;
  height: 9px;
  margin: 5px 0 0 auto;
  background: center / contain no-repeat url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 9' fill='none'%3E%3Cg stroke='%23B08D57' stroke-width='1' stroke-linecap='round'%3E%3Cpath d='M8 8 L8 1.5'/%3E%3Cpath d='M8 8 L4 2.5'/%3E%3Cpath d='M8 8 L12 2.5'/%3E%3Cpath d='M8 8 L2 5'/%3E%3Cpath d='M8 8 L14 5'/%3E%3Cpath d='M8 8 L5.5 1.8'/%3E%3Cpath d='M8 8 L10.5 1.8'/%3E%3Cpath d='M1.5 8 A6.5 6.5 0 0 1 14.5 8'/%3E%3C/g%3E%3C/svg%3E");
}
.row-top .cover,
.row-top .cover-frame {
  width: 84px;
  height: 112px;
}
.row strong {
  display: block;
  font-family: var(--font-serif);
  font-size: 1.12rem;
  font-weight: 600;
  letter-spacing: -0.01em;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.row small { display: block; margin-top: 2px; color: var(--muted); font-size: 0.9rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

.release-week-nav {
  display: flex;
  justify-content: space-between;
  gap: 16px;
  margin: 24px 0 8px;
  font-size: 0.95rem;
}

.release-row {
  display: grid;
  grid-template-columns: 56px minmax(0, 1fr) 72px 140px;
  column-gap: 12px;
  align-items: center;
  padding: 14px 0;
  border-bottom: 1px solid var(--line);
  text-decoration: none;
  color: inherit;
}

.release-row:first-of-type { border-top: 1px solid var(--line); }

.release-row:hover { background: linear-gradient(90deg, transparent, var(--surface-hover) 40%, transparent); }

.release-info { min-width: 0; }
.release-row strong { display: block; font-size: 1.05rem; }
.release-row small { display: block; margin-top: 2px; color: var(--muted); font-size: 0.9rem; }
.release-score {
  display: flex;
  justify-content: center;
  align-items: center;
  width: 72px;
  min-width: 72px;
}
.release-score .score { margin-left: 0; }
.release-status {
  display: flex;
  align-items: center;
  justify-content: flex-start;
  width: 140px;
  min-width: 0;
  max-width: 100%;
}
.release-status:empty { visibility: hidden; }
.release-row .provisional,
.release-row .release-label {
  margin-left: 0;
  max-width: 100%;
}

.release-coming { margin-top: 28px; }
.release-coming .release-row {
  grid-template-columns: minmax(0, 1fr);
  column-gap: 0;
}

.week-carousel {
  margin: 0 0 28px;
  padding: 16px 16px 12px;
  border: 1px solid var(--brass);
  border-radius: 3px;
  background: linear-gradient(180deg, var(--panel) 0%, var(--surface-muted) 100%);
  outline: 1px solid var(--brass-soft);
  outline-offset: 2px;
}
.week-carousel-head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 12px;
  flex-wrap: wrap;
}
.week-carousel-head h2 {
  margin: 0;
  font-size: var(--fs-h2);
}
.week-carousel-head a {
  color: var(--accent);
  font-size: 0.92rem;
  text-decoration: none;
}
.week-carousel-head a:hover { text-decoration: underline; }
.week-carousel-head a:focus-visible {
  outline: 2px solid var(--brass);
  outline-offset: 2px;
}
.week-carousel-controls {
  display: flex;
  gap: 8px;
  margin-left: auto;
}
.week-carousel-controls button {
  appearance: none;
  position: relative;
  z-index: 0;
  border: 0;
  background: transparent;
  color: var(--ink);
  border-radius: 0;
  width: 32px;
  height: 32px;
  padding: 0;
  font: 600 0.95rem/1 "IBM Plex Sans", sans-serif;
  cursor: pointer;
}
.week-carousel-controls button::before,
.week-carousel-controls button::after {
  content: "";
  position: absolute;
  inset: 0;
  z-index: -1;
  clip-path: polygon(30% 0, 70% 0, 100% 30%, 100% 70%, 70% 100%, 30% 100%, 0 70%, 0 30%);
  pointer-events: none;
}
.week-carousel-controls button::before {
  background: var(--brass);
}
.week-carousel-controls button::after {
  inset: 1px;
  background: var(--panel);
}
.week-carousel-controls button:hover::after { background: var(--surface-hover); }
.week-carousel-controls button:focus-visible {
  outline: 2px solid var(--brass);
  outline-offset: 3px;
}
.week-days {
  display: grid;
  grid-template-columns: repeat(7, minmax(0, 1fr));
  gap: 6px;
  margin-bottom: 14px;
}
.week-days button {
  appearance: none;
  border: 1px solid transparent;
  background: transparent;
  color: var(--muted);
  border-radius: 3px;
  padding: 8px 4px;
  font: 500 0.78rem/1.2 "IBM Plex Sans", sans-serif;
  cursor: pointer;
  text-align: center;
}
.week-days button small {
  display: block;
  margin-top: 2px;
  font-size: 0.95rem;
  color: inherit;
  font-weight: 600;
}
.week-days button[aria-selected="true"] {
  background: var(--rose);
  border-color: var(--brass);
  color: var(--ink);
}
.week-days button:hover { background: var(--surface-hover); color: var(--ink); }
.week-days button:focus-visible {
  outline: 2px solid var(--brass);
  outline-offset: 2px;
}
.week-slide[hidden] { display: none !important; }
.week-slide-empty {
  margin: 0;
  padding: 20px 12px 16px;
  color: var(--muted);
  font-family: var(--font-serif);
  font-size: 1.02rem;
  font-style: italic;
  text-align: center;
}
.week-slide-empty::before {
  content: "";
  display: block;
  width: 42px;
  height: 20px;
  margin: 0 auto 12px;
  background: center / contain no-repeat url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 42 20' fill='none'%3E%3Cg stroke='%23B08D57' stroke-width='1.1' stroke-linecap='round'%3E%3Cpath d='M21 18 L21 3'/%3E%3Cpath d='M21 18 L10 5.5'/%3E%3Cpath d='M21 18 L32 5.5'/%3E%3Cpath d='M21 18 L5 11'/%3E%3Cpath d='M21 18 L37 11'/%3E%3Cpath d='M21 18 L14 3.8'/%3E%3Cpath d='M21 18 L28 3.8'/%3E%3Cpath d='M4 18 A17 17 0 0 1 38 18'/%3E%3C/g%3E%3C/svg%3E");
}
.week-slide .release-row { padding: 10px 0; }
.week-slide .release-row:first-of-type { border-top: none; }
.week-carousel-empty {
  margin: 0 0 12px;
  color: var(--muted);
}
.week-carousel-empty a { color: var(--accent); }
.recently-released {
  margin: 0 0 28px;
  padding: 16px 16px 8px;
  border: 1px solid var(--line);
  border-radius: 3px;
  background: var(--panel);
}
.recently-released h2 {
  margin: 0 0 8px;
  font-size: var(--fs-h2);
}
.recently-released .release-row { padding: 10px 0; }
.recently-released .release-row:first-of-type { border-top: none; }
.recently-reviewed {
  margin: 0 0 28px;
  padding: 16px 16px 8px;
  border: 1px solid var(--line);
  border-radius: 3px;
  background: var(--panel);
}
.recently-reviewed h2 {
  margin: 0 0 8px;
  font-size: var(--fs-h2);
}
.recent-review {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  column-gap: 12px;
  align-items: center;
  padding: 10px 0;
  border-bottom: 1px solid var(--line);
}
.recent-review:first-of-type { border-top: none; }
.recent-review:last-of-type { border-bottom: none; }
.recent-review strong { display: block; font-size: 1.05rem; }
.recent-review strong a { color: inherit; text-decoration: none; }
.recent-review strong a:hover { text-decoration: underline; }
.recent-review small { display: block; margin-top: 2px; color: var(--muted); font-size: 0.9rem; }
.recent-review small a { color: var(--accent); text-decoration: none; }
.recent-review small a:hover { text-decoration: underline; }
.recent-review .score { margin-left: 0; }

@media (max-width: 600px) {
  .week-carousel { padding: 12px 10px 8px; }
  .week-days { gap: 2px; }
  .week-days button { padding: 6px 2px; font-size: 0.7rem; }
  .week-days button small { font-size: 0.85rem; }
  .recently-released { padding: 12px 10px 6px; }
  .recently-reviewed { padding: 12px 10px 6px; }
}

.cover-frame {
  position: relative;
  display: block;
  width: 56px;
  height: 75px;
  flex: none;
  overflow: hidden;
  border-radius: 2px;
  border: 1px solid var(--line);
  background: var(--rose);
}
.cover-frame picture,
.cover-frame .cover {
  display: block;
  width: 100%;
  height: 100%;
}
.cover {
  width: 56px;
  height: 75px;
  object-fit: cover;
  border-radius: 2px;
  background: var(--rose);
  flex: none;
  box-shadow: none;
  border: 1px solid var(--line);
}
.cover-ph {
  display: grid;
  place-items: center;
  width: 56px;
  height: 75px;
  flex: none;
  border-radius: 2px;
  border: 1px solid var(--line);
  background: var(--rose);
  color: transparent;
  font-size: 0;
  line-height: 0;
  overflow: hidden;
}
.cover-ph::before {
  content: "";
  display: block;
  width: 28px;
  height: 14px;
  background: center / contain no-repeat url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 28 14' fill='none'%3E%3Cg stroke='%23B08D57' stroke-width='1.1' stroke-linecap='round'%3E%3Cpath d='M14 12.5 L14 2.2'/%3E%3Cpath d='M14 12.5 L7.2 4'/%3E%3Cpath d='M14 12.5 L20.8 4'/%3E%3Cpath d='M14 12.5 L3.5 7.8'/%3E%3Cpath d='M14 12.5 L24.5 7.8'/%3E%3Cpath d='M14 12.5 L9.5 2.8'/%3E%3Cpath d='M14 12.5 L18.5 2.8'/%3E%3Cpath d='M2.8 12.5 A11.2 11.2 0 0 1 25.2 12.5'/%3E%3C/g%3E%3C/svg%3E");
}
.cover-frame .cover { border: 0; border-radius: 0; }
.cover-frame--lg,
.cover-ph-lg {
  width: 140px;
  height: 198px;
}
.cover-ph-lg::before {
  width: 42px;
  height: 20px;
}

.cover-lg {
  width: 140px;
  height: 198px;
  object-fit: cover;
  border-radius: 1px;
  background: var(--accent-mid);
  border: 1px solid var(--brass);
  box-shadow: none;
}

.game-hero {
  display: flex;
  gap: 22px;
  align-items: flex-start;
  margin: 22px 0 8px;
}

.game-hero .text { min-width: 0; flex: 1; }
.game-hero .page { margin: 0 0 12px; }

.score-hero {
  display: flex;
  flex-wrap: wrap;
  align-items: flex-end;
  gap: 10px 18px;
  margin: 0 0 16px;
  padding: 16px 20px;
  border: 2px solid var(--brass);
  border-radius: 1px;
  background: var(--bg);
  color: var(--ink);
  box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--brass) 55%, transparent);
  position: relative;
}

.score-hero::before,
.score-hero::after {
  content: "";
  position: absolute;
  top: 50%;
  width: 0;
  height: 0;
  border-style: solid;
  transform: translateY(-50%);
  pointer-events: none;
}

.score-hero::before {
  left: -1px;
  border-width: 10px 8px 10px 0;
  border-color: transparent var(--brass) transparent transparent;
}

.score-hero::after {
  right: -1px;
  border-width: 10px 0 10px 8px;
  border-color: transparent transparent transparent var(--brass);
}

.score-hero-value {
  font-family: var(--font-score);
  font-size: clamp(2.6rem, 6vw, 3.4rem);
  font-weight: 700;
  line-height: 0.95;
  letter-spacing: -0.02em;
  color: var(--ink);
  font-variant-numeric: tabular-nums;
}

.score-hero-copy {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
  padding-bottom: 4px;
}

.score-hero-label {
  color: var(--brass);
  font-size: 0.78rem;
  font-weight: 650;
  letter-spacing: 0.08em;
  text-transform: uppercase;
}

.score-hero-meta {
  color: var(--muted);
  font-size: 0.92rem;
}

/* Provisional hero: lighter outline frame. */
.score-hero:has([data-provisional="1"]) {
  background: transparent;
  border-color: color-mix(in srgb, var(--brass) 55%, var(--line));
  box-shadow: none;
  color: var(--ink);
}
.score-hero:has([data-provisional="1"])::before,
.score-hero:has([data-provisional="1"])::after {
  opacity: 0.45;
}
.score-hero:has([data-provisional="1"]) .score-hero-value { color: var(--ink); font-weight: 500; }
.score-hero:has([data-provisional="1"]) .score-hero-label { color: var(--brass); }
.score-hero:has([data-provisional="1"]) .score-hero-meta { color: var(--muted); }
.score-hero:has([data-provisional="1"]) .provisional {
  border-color: color-mix(in srgb, var(--brass) 45%, var(--line));
  color: var(--muted);
  background: transparent;
}

.synopsis {
  margin: 0 0 14px;
  max-width: 42rem;
  color: var(--text-body);
  font-size: 1.02rem;
  line-height: 1.55;
}

.critics-say {
  margin: 20px 0 8px;
  padding: 16px 18px;
  border: 1px solid var(--line);
  border-radius: 12px;
  background: var(--panel);
}
.critics-say h2 {
  margin: 0 0 10px;
  font-family: var(--font-serif);
  font-size: var(--fs-h2);
}
.critics-say-body p {
  margin: 0 0 12px;
  max-width: 42rem;
  color: var(--text-body);
  font-size: 0.98rem;
  line-height: 1.55;
}
.critics-say-body p:last-child { margin-bottom: 0; }
.critics-say a { color: var(--accent); }
.critics-say > .muted { margin: 0; max-width: 42rem; }

.reviews { margin-top: 22px; }
.reviews h2 {
  margin: 0 0 10px;
  font-family: var(--font-serif);
  font-size: var(--fs-h2);
}
.review, .unscored {
  display: grid;
  grid-template-columns: 1fr auto;
  gap: 8px 16px;
  padding: 14px 0;
  border-bottom: 1px solid var(--line);
}
/* `display: grid` above would otherwise override the hidden attribute. */
.review[hidden],
.unscored[hidden] {
  display: none !important;
}
.review:first-of-type, .unscored:first-of-type { border-top: 1px solid var(--line); }
.review strong, .unscored strong { display: block; font-size: 1.02rem; }
.review small, .unscored small {
  display: block;
  margin-top: 3px;
  color: var(--muted);
  font-size: 0.9rem;
}
.review .z,
.review .mapped {
  color: var(--accent);
  font-family: "IBM Plex Serif", Georgia, serif;
  font-size: 1.15rem;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  text-align: right;
}
.review .excerpt, .unscored .excerpt {
  grid-column: 1 / -1;
  margin: 0;
  color: var(--text-body);
  font-size: 0.95rem;
  line-height: 1.5;
  max-width: 42rem;
}
.review .source, .unscored .source {
  grid-column: 1 / -1;
  font-size: 0.88rem;
}
.review strong a, .unscored strong a { color: inherit; text-decoration: none; }
.review strong a:hover, .unscored strong a:hover { color: var(--accent); text-decoration: underline; }
.review .source a, .unscored .source a { color: var(--accent); }
.review .source.unavailable, .unscored .source.unavailable { color: var(--muted); }

@media (max-width: 640px) {
  .game-hero { flex-direction: column; }
  .cover-lg { width: 110px; height: 156px; }
}

.score:not(.score-meta-num) {
  position: relative;
  font-family: var(--font-score);
  font-size: var(--fs-score);
  font-weight: 700;
  color: var(--ink);
  background: var(--bg);
  border: 1.5px solid var(--brass);
  border-radius: 1px;
  box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--brass) 45%, transparent);
  padding: 0.18em 0.55em 0.14em;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  text-align: center;
  flex: none;
  margin-left: 12px;
  line-height: 1.05;
  letter-spacing: -0.02em;
}

.score:not(.score-meta-num)::before,
.score:not(.score-meta-num)::after {
  content: "";
  position: absolute;
  top: 50%;
  width: 0;
  height: 0;
  border-style: solid;
  transform: translateY(-50%);
  pointer-events: none;
}

.score:not(.score-meta-num)::before {
  left: -1px;
  border-width: 7px 6px 7px 0;
  border-color: transparent var(--brass) transparent transparent;
}

.score:not(.score-meta-num)::after {
  right: -1px;
  border-width: 7px 0 7px 6px;
  border-color: transparent transparent transparent var(--brass);
}

.score-compact {
  display: inline-flex;
  justify-content: center;
  align-items: baseline;
  min-width: 3.4rem;
}

/* Provisional: outline-only brass frame, lighter weight. */
a.row:has(.provisional) > .score:not(.score-meta-num),
.release-row:has(.provisional) .score:not(.score-meta-num) {
  background: transparent;
  color: var(--ink);
  font-weight: 500;
  border-color: color-mix(in srgb, var(--brass) 50%, var(--line));
  box-shadow: none;
}

a.row:has(.provisional) > .score:not(.score-meta-num)::before,
a.row:has(.provisional) > .score:not(.score-meta-num)::after,
.release-row:has(.provisional) .score:not(.score-meta-num)::before,
.release-row:has(.provisional) .score:not(.score-meta-num)::after {
  opacity: 0.4;
}

.score-pending {
  background: transparent !important;
  border: 1px dashed var(--rose) !important;
  color: var(--muted) !important;
  font-weight: 500 !important;
  font-family: var(--font-serif) !important;
  font-size: 1.35rem !important;
  box-shadow: none !important;
  min-width: 3.4rem;
}

.score-pending::before,
.score-pending::after {
  display: none !important;
}

.release-label {
  display: inline-block;
  padding: 2px 8px;
  border-radius: 1px;
  background: transparent;
  border: 1px solid color-mix(in srgb, var(--brass) 55%, var(--line));
  color: var(--muted);
  font-size: 0.72rem;
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  white-space: nowrap;
}

/* Decision: only the sorted figure is the headline. Sort by score shows the
   SourceCritic score; the simple mean stays in the subtitle. `inline-flex`
   would otherwise paint the hidden figure beside it. */
.score-compact[hidden],
[data-score-display][hidden],
[data-mean-display][hidden],
[data-z-display][hidden],
[data-score-meta][hidden],
[data-z-meta][hidden] {
  display: none !important;
}

.score-compact .frac {
  display: inline-block;
  flex: 0 0 auto;
  max-width: 0;
  overflow: hidden;
  opacity: 0;
  vertical-align: bottom;
  transition: max-width 0.22s ease, opacity 0.18s ease;
}

.score-compact:hover .frac,
.score-compact:focus-visible .frac,
.score-hero:hover .frac,
.score-hero:focus-within .frac,
.score-compact.score-open .frac {
  max-width: 5ch;
  opacity: 1;
}

/* Decision: the hero and the list subtitle use the same hover fraction as the
   headline number, without the wide list-score slot. */
.score-hero-value.score-compact,
.score-meta-num.score-compact {
  min-width: 0;
}

/* Decision: discovery lists show the score and the simple mean together, both
   as headline figures, so the gap is visible without opening the game.
   Red means the score is above the mean; burgundy marks the mean itself. */
.score-pair {
  display: flex;
  gap: 16px;
  align-items: flex-end;
  flex: none;
}
.score-pair-item {
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  gap: 2px;
  min-width: 3.2rem;
}
.score-pair-item .score-compact {
  font-family: var(--font-score);
  font-size: var(--fs-score);
  font-weight: 700;
  color: var(--on-band);
  background: var(--accent);
  border: 2px solid var(--accent);
  border-radius: 10px;
  padding: 0.18em 0.42em 0.14em;
  font-variant-numeric: tabular-nums;
}
.score-pair .cmp-low .score-compact {
  color: #fff;
  background: var(--cmp-low);
  border-color: var(--cmp-low);
}
.score-pair .cmp-high .score-compact {
  color: #fff;
  background: var(--cmp-high);
  border-color: var(--cmp-high);
}
.score-pair-item small {
  margin: 0;
  color: var(--muted);
  font-size: 0.68rem;
  font-weight: 650;
  letter-spacing: 0.06em;
  text-transform: uppercase;
}

.walk {
  margin-top: 8px;
  border: 1px solid var(--line);
  border-radius: 16px;
  overflow: hidden;
  background: #fff;
}

.step {
  padding: 22px 22px 20px;
  border-top: 1px solid var(--line);
}

.step:first-child { border-top: 0; }

.step-label {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  margin: 0 0 8px;
  color: var(--accent);
  font-size: 0.78rem;
  font-weight: 650;
  letter-spacing: 0.06em;
  text-transform: uppercase;
}

.step h2 {
  margin: 0 0 8px;
  font-family: var(--font-serif);
  font-size: var(--fs-h2);
  font-weight: 600;
  letter-spacing: -0.02em;
}

.step p {
  margin: 0 0 14px;
  max-width: 42rem;
  color: var(--text-body);
}

.panel {
  margin-top: 4px;
  border: 1px solid var(--brass);
  border-radius: 3px;
  overflow: hidden;
  background: var(--surface-muted);
  outline: 1px solid var(--brass-soft);
  outline-offset: 2px;
}

.panel .block {
  padding: 14px 16px;
  overflow: auto;
}

.panel .block + .block {
  border-top: 1px solid var(--line);
}

.block .tag {
  display: block;
  margin-bottom: 8px;
  font-size: 0.72rem;
  font-weight: 650;
  letter-spacing: 0.08em;
  text-transform: uppercase;
}

.math {
  color: #3d1528;
  background: linear-gradient(180deg, #faf0f4 0%, #f3e0e8 100%);
}

.math .tag { color: var(--accent); }

.math .tex {
  overflow-x: auto;
  font-size: 1.02rem;
}

.math .katex-display { margin: 0.55em 0; }

.math .katex-display:first-child { margin-top: 0.15em; }

.math .katex-display:last-child { margin-bottom: 0.15em; }

.code {
  background: var(--code-bg);
  color: var(--code-ink);
  font: 0.86rem/1.55 "IBM Plex Mono", ui-monospace, monospace;
}

.code .tag { color: #d4a0b8; }

.code code {
  display: block;
  white-space: pre;
  font: inherit;
}

.stats {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 10px;
  margin: 16px 0 22px;
}

.stat {
  padding: 12px 14px;
  border: 1px solid var(--line);
  border-radius: 12px;
  background: var(--surface-muted);
}

.stat .label {
  display: block;
  margin-bottom: 4px;
  color: var(--muted);
  font-size: 0.78rem;
  letter-spacing: 0.04em;
  text-transform: uppercase;
}

.stat .value {
  font-family: "IBM Plex Serif", Georgia, serif;
  font-size: 1.25rem;
  font-variant-numeric: tabular-nums;
}

.empty {
  margin: 18px 0 0;
  padding: 22px;
  border: 1px dashed var(--line);
  border-radius: 14px;
  color: var(--muted);
  text-align: center;
}

.outlet-search {
  margin: 4px 0 12px;
}

.outlet-search label {
  display: flex;
  flex-direction: column;
  gap: 4px;
  color: var(--muted);
  font-size: 0.78rem;
  letter-spacing: 0.04em;
  text-transform: uppercase;
}

.outlet-search input[type="search"] {
  font: inherit;
  text-transform: none;
  letter-spacing: 0;
  color: var(--ink);
  width: 100%;
  border: 1px solid var(--rose);
  border-radius: 3px;
  background: white;
  padding: 10px 12px;
}

.outlet-search input[type="search"]::placeholder {
  color: color-mix(in srgb, var(--muted) 75%, white);
}

.outlet-search input[type="search"]:focus-visible {
  outline: 2px solid var(--brass);
  outline-offset: 2px;
}

.browse-controls {
  margin: 4px 0 14px;
  padding: 14px;
  border: 1px solid var(--rose);
  border-radius: 3px;
  background: var(--bg);
}

.filters {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 10px;
  margin: 0;
  padding: 0;
  border: 0;
  background: transparent;
}

.filters .filter-search {
  grid-column: 1 / -1;
}

.filters label {
  display: flex;
  flex-direction: column;
  gap: 4px;
  color: var(--muted);
  font-size: 0.78rem;
  letter-spacing: 0.04em;
  text-transform: uppercase;
}

.filters select,
.filters input[type="search"] {
  font: inherit;
  text-transform: none;
  letter-spacing: 0;
  color: var(--ink);
  border: 1px solid var(--rose);
  border-radius: 3px;
  background: white;
  padding: 8px 10px;
}

.filters select { cursor: pointer; }

.filters input[type="search"] {
  width: 100%;
}

.filters input[type="search"]::placeholder {
  color: color-mix(in srgb, var(--muted) 75%, white);
}

.filters select:focus-visible,
.filters input[type="search"]:focus-visible {
  outline: 2px solid var(--brass);
  outline-offset: 2px;
}

.browse-toolbar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 10px 16px;
  margin-top: 12px;
  padding-top: 12px;
  border-top: 1px solid var(--line);
}

.sort {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
  margin: 4px 0 16px;
  color: var(--muted);
  font-size: 0.9rem;
}

.browse-controls .sort { margin: 0; }

.sort .label {
  margin-right: 4px;
  font-size: 0.78rem;
  letter-spacing: 0.04em;
  text-transform: uppercase;
}

.sort a,
nav.sort button[data-sort] {
  appearance: none;
  display: inline-flex;
  align-items: center;
  padding: 5px 11px;
  border-radius: 3px;
  color: var(--muted);
  text-decoration: none;
  border: 1px solid var(--rose);
  background: white;
  font: inherit;
  cursor: pointer;
  line-height: 1.2;
}

.sort a:hover,
nav.sort button[data-sort]:hover {
  color: var(--ink);
  background: var(--surface-hover);
}

.sort a[aria-current="true"],
nav.sort button[data-sort][aria-current="true"] {
  color: var(--on-band);
  background: var(--accent);
  border-color: var(--brass);
  font-weight: 600;
}

.sort a[aria-current="true"]:hover,
nav.sort button[data-sort][aria-current="true"]:hover {
  color: var(--on-band);
  background: color-mix(in srgb, var(--accent) 88%, var(--ink));
  border-color: var(--brass);
}

.sort a:focus-visible,
nav.sort button[data-sort]:focus-visible {
  outline: 2px solid var(--brass);
  outline-offset: 2px;
}

nav.sort button[data-sort][aria-current="true"][data-dir="asc"]::after { content: " ↑"; }
nav.sort button[data-sort][aria-current="true"][data-dir="desc"]::after { content: " ↓"; }

.port-filter {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  align-items: center;
  margin: 0 0 12px;
}
.port-filter button {
  appearance: none;
  position: relative;
  display: inline-flex;
  align-items: center;
  gap: 8px;
  border: 1px solid color-mix(in srgb, var(--gold, var(--accent)) 42%, var(--line));
  background: var(--surface, transparent);
  color: var(--muted);
  border-radius: 2px;
  padding: 5px 12px;
  font: inherit;
  font-size: 0.8rem;
  font-weight: 600;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  cursor: pointer;
  transition: border-color 140ms ease, background-color 140ms ease, color 140ms ease, box-shadow 140ms ease;
}
.port-filter button:hover {
  border-color: var(--gold, var(--accent));
  background: var(--surface-hover);
  color: var(--ink);
}
.port-filter .port-score {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  margin: 0;
  padding: 0;
  min-width: 0;
  font-size: 0.9rem;
  font-weight: 700;
  letter-spacing: 0;
  font-variant-numeric: tabular-nums;
  color: var(--accent);
}
.port-filter .port-score::before {
  content: "◆";
  font-size: 0.45rem;
  color: color-mix(in srgb, var(--gold, var(--accent)) 75%, transparent);
}
.port-filter button[aria-pressed="true"] {
  border-color: var(--gold, var(--accent));
  color: var(--text);
  background: color-mix(in srgb, var(--gold, var(--accent)) 12%, var(--surface, transparent));
  box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--gold, var(--accent)) 45%, transparent);
}
.port-filter button[aria-pressed="true"] .port-score::before {
  color: var(--gold, var(--accent));
}
.port-filter-meta {
  margin: 0 0 10px;
  color: var(--muted);
  font-size: 0.92rem;
}
.ports {
  margin: 8px 0 22px;
}
.ports .port-card {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 72px;
  align-items: center;
  column-gap: 16px;
  border-top: 1px solid var(--line);
  padding: 10px 0;
}
.ports .port-card:last-child {
  border-bottom: 1px solid var(--line);
}
.port-card .port-copy {
  min-width: 0;
}
.port-card h3 {
  margin: 0;
  font-size: 1rem;
  font-weight: 600;
}
.port-card .port-meta {
  margin: 2px 0 0;
  color: var(--muted);
  font-size: 0.9rem;
}
.port-card .port-score {
  margin-left: 0;
  display: flex;
  justify-content: flex-end;
  align-items: center;
  width: 72px;
  min-width: 0;
}
.port-card .port-score .score:not(.score-meta-num) { margin-left: 0; }
.port-card .score-pending {
  border: 0 !important;
  color: var(--muted) !important;
  font-family: var(--font-sans) !important;
  font-size: 0.95rem !important;
  min-width: 0;
  white-space: nowrap;
}

.filter-reset {
  appearance: none;
  border: 0;
  background: transparent;
  color: var(--accent);
  font: inherit;
  font-size: 0.88rem;
  font-weight: 600;
  cursor: pointer;
  padding: 4px 2px;
  text-decoration: underline;
  text-underline-offset: 3px;
}

.filter-reset:hover { color: var(--ink); }

.filter-reset[hidden] { display: none; }

.filter-meta {
  margin: -6px 0 14px;
  color: var(--muted);
  font-size: 0.9rem;
}

.row small .cmp-high,
.row small .cmp-low {
  font-variant-numeric: tabular-nums;
  font-weight: 600;
}

.row small .cmp-high { color: var(--accent); }
.row small .cmp-low { color: var(--cmp-low); }

/* Simple mean in the list subtitle: burgundy, regular weight — not a cmp tone. */
.row small .score-meta-num {
  color: var(--accent);
  font-weight: 400;
  font-variant-numeric: tabular-nums;
}
.row small .cmp-high .score-meta-num,
.row small .cmp-low .score-meta-num {
  color: inherit;
  font-weight: inherit;
}

.about-block {
  margin: 22px 0 0;
  padding: 22px 22px 20px;
  border: 1px solid var(--line);
  border-radius: 16px;
  background: var(--panel);
}

.about-block > h2 {
  margin: 0 0 8px;
  font-family: var(--font-serif);
  font-size: var(--fs-h2);
  font-weight: 600;
  letter-spacing: -0.02em;
}

.about-block > .lead {
  margin-bottom: 14px;
}

.faq {
  border-top: 1px solid var(--line);
}

.faq details {
  border-bottom: 1px solid var(--line);
}

.faq details:last-child { border-bottom: 0; }

.faq summary {
  cursor: pointer;
  list-style: none;
  padding: 14px 0;
  font-weight: 600;
  color: var(--ink);
}

.faq summary::-webkit-details-marker { display: none; }

.faq summary::before {
  content: "+";
  display: inline-block;
  width: 1.1em;
  margin-right: 6px;
  color: var(--accent);
  font-weight: 650;
}

.faq details[open] summary::before { content: "–"; }

.faq details p {
  margin: 0 0 14px;
  max-width: 42rem;
  color: var(--text-body);
}

.about-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
  margin-top: 4px;
}

.about-actions a {
  display: inline-flex;
  align-items: center;
  padding: 9px 14px;
  border-radius: 999px;
  text-decoration: none;
  font-weight: 600;
  font-size: 0.92rem;
  color: var(--accent);
  background: var(--accent-soft);
  border: 1px solid color-mix(in srgb, var(--accent) 22%, white);
}

.about-actions a:hover { background: var(--accent-mid); }

.about-actions a.secondary {
  color: var(--ink);
  background: var(--surface-hover);
  border-color: var(--line);
  font-weight: 500;
}

.about-actions a.secondary:hover { background: var(--accent-mid); }

/*
  Default: single centered column. From 1280px up, a visible ad rail adds
  main (max 880) + 32px gap + 300px, centered (~1212px). Header/footer are
  full-bleed outside the shell. An absent, hidden, or .is-empty rail stays
  out of the grid so the content column remains centered.
*/
.page-shell {
  display: grid;
  grid-template-columns: minmax(0, 880px);
  justify-content: center;
  overflow: visible;
}

.page-shell > main {
  width: 100%;
  max-width: 880px;
  min-width: 0;
  margin: 0 0 64px;
}

.site-ad-rail {
  display: none;
  position: sticky;
  top: 104px;
  width: 100%;
  max-width: 300px;
  margin: 24px 0 48px;
  padding: 0;
  align-self: start;
  z-index: 0;
}

.site-ad-label {
  display: block;
  margin: 0 0 6px;
  color: var(--muted);
  font-size: 0.7rem;
  font-weight: 600;
  letter-spacing: 0.1em;
  text-transform: uppercase;
}

.site-ad-slot {
  display: block;
  width: 100%;
  min-height: 0;
  overflow: hidden;
  border-radius: 0;
  background: transparent;
  border: 0;
}

.ad-home-end { display: block; margin: 20px 0; }
.ad-unit { margin: 16px 0; }
.ad-unit.rect .site-ad-slot { min-height: 0; }
.ad-unit.is-loaded .site-ad-slot { min-height: 250px; }
.ad-unit.site-ad-rail.is-loaded .site-ad-slot { min-height: 600px; }
.ad-unit.is-empty,
.ad-unit:not(.is-loaded),
.ad-unit[hidden] { display: none !important; }

.pager {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 12px;
  margin: 18px 0 0;
}
.pager a {
  padding: 6px 12px;
  border-radius: 999px;
  border: 1px solid var(--line);
  color: var(--ink);
  text-decoration: none;
  background: white;
}
.pager a:hover { background: var(--surface-hover); }

.provisional, .early {
  display: inline-block;
  margin-left: 6px;
  padding: 2px 8px;
  border-radius: 1px;
  background: transparent;
  border: 1px solid color-mix(in srgb, var(--brass) 55%, var(--line));
  color: var(--muted);
  font-size: 10px;
  font-weight: 600;
  letter-spacing: .06em;
  text-transform: uppercase;
  white-space: nowrap;
  max-width: 100%;
  box-sizing: border-box;
}
.title-block .provisional,
.port-copy .provisional {
  display: inline-block;
  margin-top: 6px;
  margin-left: 0;
}

.buy-block {
  margin: 0 0 14px;
  padding: 0;
  border: 0;
  background: transparent;
}
.buy-block h2 {
  margin: 0 0 6px;
  font-family: "IBM Plex Sans", sans-serif;
  font-size: 0.78rem;
  font-weight: 650;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--muted);
}
.buy-actions { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 10px; }
.buy-actions a {
  display: inline-flex;
  flex-direction: column;
  gap: 2px;
  padding: 8px 12px;
  border-radius: 12px;
  border: 1px solid var(--line);
  background: white;
  color: var(--ink);
  text-decoration: none;
  font-weight: 600;
}
.buy-actions a small { font-weight: 500; color: var(--muted); }
.buy-note { margin: 8px 0 0; color: var(--muted); font-size: 0.88rem; }

.newsletter {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  align-items: center;
  margin: 8px 0 0;
}
.newsletter input[type="email"] {
  font: inherit;
  padding: 8px 10px;
  border: 1px solid var(--line);
  border-radius: 10px;
  min-width: min(260px, 100%);
}
.newsletter button {
  appearance: none;
  border: 0;
  border-radius: 999px;
  padding: 8px 14px;
  background: var(--accent);
  color: white;
  font: inherit;
  font-weight: 600;
  cursor: pointer;
}

.site-footer {
  width: 100%;
  margin: 0;
  padding: 28px 0 32px;
  border-top: 2px solid var(--brass);
  box-shadow: 0 -1px 0 var(--brass);
  background: var(--band);
  color: var(--on-band-muted);
  font-size: 0.9rem;
}
.footer-inner {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  gap: 20px 40px;
  align-items: start;
}
.footer-brand {
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-width: 0;
}
.footer-brand .brand { align-self: flex-start; }
.footer-brand .brand svg { height: 36px; width: auto; }
.footer-brand p {
  margin: 0;
  max-width: 60ch;
  line-height: 1.45;
}
.site-footer nav {
  display: flex;
  flex-wrap: wrap;
  gap: 8px 16px;
  justify-content: flex-end;
  margin: 0;
}
.site-footer a { color: var(--on-band-accent); }
.site-footer a:hover { color: var(--on-band); }
.footer-end {
  grid-column: 1 / -1;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
  margin-top: 8px;
  text-align: center;
}
.footer-fan {
  display: block;
  line-height: 0;
}
.footer-fan svg {
  display: block;
  width: 72px;
  height: auto;
}
.footer-copy {
  margin: 0;
  color: var(--on-band-muted);
  font-size: 0.84rem;
}
@media (max-width: 767px) {
  .footer-inner {
    grid-template-columns: 1fr;
    gap: 18px;
  }
  .site-footer nav {
    justify-content: flex-start;
  }
}

.cookie-banner {
  position: fixed;
  left: 0;
  right: 0;
  bottom: 0;
  z-index: 40;
  display: flex;
  flex-wrap: wrap;
  gap: 8px 12px;
  align-items: center;
  justify-content: space-between;
  margin: 0;
  padding: 8px 12px;
  border: 0;
  border-top: 1px solid var(--line);
  border-radius: 0;
  background: #fff;
  box-shadow: 0 -4px 16px rgba(26, 18, 24, 0.06);
}
html.sc-consent-set .cookie-banner,
.cookie-banner[hidden] { display: none !important; }
.cookie-banner p {
  margin: 0;
  max-width: 42rem;
  color: var(--text-body);
  font-size: 0.88rem;
  line-height: 1.35;
}
.cookie-banner .cookie-actions { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
.cookie-banner .cookie-actions a { color: var(--accent); font-size: 0.88rem; }
.cookie-banner button {
  appearance: none;
  border-radius: 999px;
  padding: 6px 14px;
  font: inherit;
  font-weight: 600;
  cursor: pointer;
  border: 1px solid var(--line);
  background: white;
  color: var(--ink);
  min-width: 5.5rem;
}
.cookie-banner .accept,
.cookie-banner .reject { border: 1px solid var(--line); background: white; color: var(--ink); }
@media (max-width: 640px) {
  .cookie-banner { padding: 8px 10px; gap: 6px 10px; }
  .cookie-banner p { font-size: 0.84rem; }
}

.site-ad-slot .adsbygoogle,
.site-ad-slot > * {
  width: 100% !important;
  max-width: 100%;
}

@media (min-width: 1280px) {
  .page-shell {
    display: grid;
    grid-template-columns: minmax(0, 880px);
    justify-content: center;
    align-items: start;
  }
  .page-shell:has(> aside.site-ad-rail:not(.is-empty):not([hidden])) {
    grid-template-columns: minmax(0, 880px) 300px;
    column-gap: 32px;
    justify-content: center;
  }
  .page-shell > main {
    grid-column: 1;
    margin: 24px 0 64px;
  }
  .site-ad-rail.is-loaded {
    display: block !important;
    grid-column: 2;
  }
  .ad-home-end { display: none !important; }
}

@media (max-width: 1279px) {
  .site-ad-rail,
  .ad-inlist {
    display: none !important;
  }
  .ad-home-end.is-loaded { display: block !important; }
}

@media (max-width: 720px) {
  main { padding: 22px 0 32px; }
  .site-footer { padding: 22px 0 28px; }
  .stats { grid-template-columns: 1fr 1fr; }
  .filters { grid-template-columns: 1fr; }
  .browse-toolbar { align-items: flex-start; }
  .ad-inlist { display: none !important; }
}

@media (max-width: 600px) {
  .row { gap: 10px; }
  .row-secondary { display: none !important; }
  .row strong { white-space: normal; overflow-wrap: anywhere; }
  .row-rank { width: 32px; min-width: 32px; font-size: 22px; }
  .score:not(.score-meta-num) { font-size: 1.35rem; margin-left: 6px; }
  .score-pair { gap: 10px; }
  .score-pair-item .score-compact { font-size: 1.35rem; }
  .cover,
  .cover-frame,
  .cover-ph { width: 44px; height: 59px; }
  .row-top .cover,
  .row-top .cover-frame { width: 66px; height: 88px; }
  .release-row {
    grid-template-columns: 44px minmax(0, 1fr) 64px;
    column-gap: 8px;
    row-gap: 4px;
    align-items: start;
  }
  .release-row > .cover-frame,
  .release-row > .cover-ph {
    grid-row: 1 / span 2;
  }
  .release-info { grid-column: 2; grid-row: 1; }
  .release-score {
    grid-column: 3;
    grid-row: 1 / span 2;
    width: 64px;
    min-width: 64px;
    align-self: center;
  }
  .release-status {
    grid-column: 2;
    grid-row: 2;
    width: auto;
    max-width: 100%;
  }
  .release-row strong { white-space: normal; overflow-wrap: anywhere; }
  .release-row .release-label {
    font-size: 0.64rem;
    padding: 2px 6px;
    letter-spacing: 0.06em;
  }
  .release-row .provisional {
    font-size: 10px;
    padding: 2px 6px;
    letter-spacing: .06em;
  }
  #game-list .row { column-gap: 16px; }
  #game-list .row > .score,
  #game-list .row .score:not(.score-meta-num) { margin-left: 0; }
}

.about-actions button {
  appearance: none;
  border: 1px solid var(--line);
  background: var(--panel);
  color: var(--ink);
  border-radius: 999px;
  padding: 6px 12px;
  font: 500 13px/1.2 "IBM Plex Sans", sans-serif;
  cursor: pointer;
}
.about-actions button:hover { background: var(--surface-hover); }

/* Hero secondary User Score chip + editorial reviews tablist. */
.hero-user-score {
  display: inline-flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 10px 12px;
  margin-top: 10px;
  padding: 8px 12px;
  background: var(--surface-muted);
  border: 1px solid var(--line);
  border-radius: 2px;
}
.hero-user-value {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 2.6rem;
  padding: 0.12em 0.42em 0.08em;
  font-family: var(--font-score);
  font-size: 1.25rem;
  font-weight: 700;
  line-height: 1.05;
  font-variant-numeric: tabular-nums;
  color: var(--ink);
  background: var(--panel);
  border: 1px solid color-mix(in srgb, var(--brass) 60%, var(--line));
  border-radius: 1px;
}
.hero-user-value.is-empty {
  color: var(--muted);
  font-weight: 500;
  background: transparent;
  border-style: dashed;
}
.hero-user-copy { display: grid; gap: 1px; min-width: 0; }
.hero-user-label {
  color: var(--muted);
  font-size: 0.68rem;
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
}
.hero-user-meta { color: var(--ink); font-size: 0.86rem; }
.hero-user-meta .provisional { margin-left: 6px; vertical-align: 1px; }
.hero-user-cta {
  margin-left: auto;
  padding: 4px 11px;
  font-size: 0.84rem;
  font-weight: 500;
  color: var(--accent);
  text-decoration: none;
  background: var(--panel);
  border: 1px solid var(--accent-mid);
  border-radius: 999px;
  white-space: nowrap;
}
.hero-user-cta:hover {
  background: var(--accent-soft);
  border-color: var(--accent);
}
.source-seal[hidden] { display: none !important; }
.source-seal {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  margin-top: 10px;
  padding: 5px 11px 5px 9px;
  color: var(--ink);
  background: var(--panel);
  border: 1px solid var(--brass);
  border-radius: 1px;
  font-size: 0.72rem;
  font-weight: 650;
  letter-spacing: 0.08em;
  text-transform: uppercase;
}
.source-seal::before {
  content: "";
  width: 0.55rem;
  height: 0.55rem;
  background: var(--brass);
  transform: rotate(45deg);
  flex: none;
}
.reviews-tabs { margin-top: 26px; }
.reviews-tablist {
  display: flex;
  flex-wrap: wrap;
  gap: 20px;
  border-bottom: 1px solid var(--line);
  margin-bottom: 16px;
}
.reviews-tab {
  appearance: none;
  background: transparent;
  border: 0;
  border-bottom: 2px solid transparent;
  margin-bottom: -1px;
  padding: 10px 2px 9px;
  font-family: var(--font-serif);
  font-size: var(--fs-h2);
  font-weight: 600;
  color: var(--muted);
  cursor: pointer;
  transition: color 0.15s ease, border-color 0.15s ease;
}
.reviews-tab:hover { color: var(--ink); }
.reviews-tab:focus-visible { outline: 2px solid var(--brass); outline-offset: 2px; }
.reviews-tab[aria-selected="true"] {
  color: var(--ink);
  border-bottom-color: var(--brass);
}
.reviews-tab .tab-count {
  font-family: var(--font-sans);
  font-size: 0.88rem;
  font-weight: 500;
  font-variant-numeric: tabular-nums;
  color: var(--muted);
}
.reviews-tabs .reviews { margin-top: 0; }
#panel-critics[hidden],
.user-reviews[hidden],
#unscored-reviews[hidden] {
  display: none !important;
}

/* User reviews: community scores, visually separate from the critic score. */
.user-reviews {
  margin-top: 0;
  padding: 20px 22px 22px;
  background: var(--surface-muted);
  border: 1px solid var(--line);
  border-radius: 2px;
}
.user-reviews h2 {
  margin: 0 0 2px;
  font-family: var(--font-serif);
  font-size: var(--fs-h2);
}
.user-reviews h3 {
  margin: 0 0 10px;
  font-family: var(--font-serif);
  font-size: var(--fs-h3);
}
.ur-lede { margin: 0 0 14px; color: var(--muted); font-size: var(--fs-small); }
.ur-muted { margin: 0; color: var(--muted); font-size: 0.95rem; }
.ur-body { display: grid; gap: 14px; }
.ur-summary {
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 12px 14px;
  background: var(--panel);
  border: 1px solid var(--line);
  border-radius: 2px;
}
.ur-summary-copy { display: grid; gap: 2px; min-width: 0; }
.ur-summary-label {
  color: var(--muted);
  font-size: 0.72rem;
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
}
.ur-summary-meta { color: var(--ink); font-size: 0.95rem; }
.ur-summary-meta .provisional { vertical-align: 1px; }
.ur-score {
  flex: none;
  min-width: 2.9rem;
  padding: 0.16em 0.45em 0.12em;
  font-family: var(--font-score);
  font-size: 1.35rem;
  font-weight: 700;
  line-height: 1.05;
  letter-spacing: -0.02em;
  font-variant-numeric: tabular-nums;
  text-align: center;
  color: var(--ink);
  background: var(--panel);
  border: 1.5px solid var(--brass);
  border-radius: 1px;
}
.ur-summary .ur-score { font-size: var(--fs-score); min-width: 3.6rem; }
.ur-score-provisional {
  font-weight: 500;
  background: transparent;
  border-color: color-mix(in srgb, var(--brass) 50%, var(--line));
}
.ur-score-empty {
  font-weight: 500;
  color: var(--muted);
  background: transparent;
  border: 1px dashed var(--rose);
}
.ur-account {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 8px 12px;
  font-size: 0.95rem;
}
.ur-who { display: inline-flex; align-items: center; gap: 8px; min-width: 0; }
.ur-who strong { overflow-wrap: anywhere; }
.ur-signin,
.ur-signin-inline { color: var(--accent); font-weight: 500; }
.ur-signin-inline { font-size: 0.92rem; }
.ur-avatar {
  flex: none;
  width: 32px;
  height: 32px;
  border-radius: 50%;
  object-fit: cover;
  background: var(--accent-soft);
  border: 1px solid var(--line);
}
.ur-avatar-fallback {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--accent);
  font-weight: 600;
  font-size: 0.9rem;
}
.ur-comment .ur-avatar { width: 24px; height: 24px; font-size: 0.75rem; }
.ur-btn {
  appearance: none;
  padding: 6px 14px;
  font: 500 0.88rem/1.2 var(--font-sans);
  color: var(--on-band);
  background: var(--accent);
  border: 1px solid var(--accent);
  border-radius: 999px;
  cursor: pointer;
}
.ur-btn:hover { background: color-mix(in srgb, var(--accent) 88%, black); }
.ur-btn:focus-visible { outline: 2px solid var(--brass); outline-offset: 2px; }
.ur-btn:disabled { opacity: 0.55; cursor: default; }
.ur-btn-quiet {
  color: var(--ink);
  background: var(--panel);
  border-color: var(--line);
}
.ur-btn-quiet:hover { background: var(--surface-hover); }
.ur-btn-quiet[aria-pressed="true"],
.ur-btn-quiet[aria-expanded="true"] {
  color: var(--accent);
  background: var(--accent-soft);
  border-color: var(--accent-mid);
}
.ur-btn-danger:hover { color: var(--danger); }
.ur-form {
  display: grid;
  gap: 10px;
  padding: 14px;
  background: var(--panel);
  border: 1px solid var(--line);
  border-radius: 2px;
}
.ur-field { display: grid; gap: 4px; font-size: 0.9rem; color: var(--muted); }
.ur-field input,
.ur-field select,
.ur-field textarea {
  width: 100%;
  padding: 8px 10px;
  font: 400 1rem/1.45 var(--font-sans);
  color: var(--ink);
  background: var(--panel);
  border: 1px solid var(--line);
  border-radius: 2px;
}
.ur-field textarea { resize: vertical; min-height: 4.5rem; }
.ur-field input:focus,
.ur-field select:focus,
.ur-field textarea:focus { outline: 2px solid var(--brass-soft); border-color: var(--brass); }
.ur-field-score input { max-width: 7rem; font-family: var(--font-score); font-weight: 600; }
.ur-field-platform select { max-width: 18rem; }
.ur-form-row { display: flex; flex-wrap: wrap; gap: 12px 16px; align-items: end; }
.ur-platform-badge {
  display: inline-block;
  margin-left: 6px;
  padding: 1px 7px;
  border-radius: 1px;
  background: var(--surface-muted);
  border: 1px solid var(--line);
  color: var(--muted);
  font-size: 0.72rem;
  font-weight: 600;
  letter-spacing: 0.04em;
  vertical-align: 1px;
}
.ur-port-filter { display: flex; flex-wrap: wrap; gap: 6px; }
.ur-port-filter .ur-btn { padding: 4px 11px; font-size: 0.82rem; }
.ur-form-actions { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
.ur-form-buttons { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
.ur-form-edit { padding: 12px; background: var(--surface-muted); }
.ur-counter { color: var(--muted); font-size: 0.8rem; font-variant-numeric: tabular-nums; }
.ur-turnstile:empty { display: none; }
.ur-status, .ur-note, .ur-flash { margin: 0; font-size: 0.9rem; color: var(--muted); }
.ur-status.ur-error { color: var(--danger); }
.ur-note { padding: 8px 10px; background: var(--accent-soft); border-radius: 2px; }
.ur-flash { color: var(--accent); }
.ur-list { display: grid; gap: 10px; }
.ur-card {
  display: grid;
  gap: 10px;
  padding: 14px 16px;
  background: var(--panel);
  border: 1px solid var(--line);
  border-radius: 2px;
}
.ur-card-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 12px; }
.ur-author { display: flex; align-items: center; gap: 10px; min-width: 0; }
.ur-author-copy { display: grid; min-width: 0; }
.ur-author-copy strong { overflow-wrap: anywhere; }
.ur-date-line { display: flex; flex-wrap: wrap; align-items: baseline; gap: 6px; }
.ur-date { color: var(--muted); font-size: 0.82rem; }
.ur-edited { color: var(--muted); font-size: 0.78rem; }
.ur-text {
  margin: 0;
  max-width: 42rem;
  color: var(--text-body);
  font-size: 0.95rem;
  line-height: 1.55;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
.ur-actions { display: flex; flex-wrap: wrap; gap: 8px; }
.ur-thread { display: grid; gap: 10px; padding-top: 10px; border-top: 1px solid var(--line); }
.ur-thread[hidden] { display: none; }
.ur-comments { display: grid; gap: 10px; margin: 0; padding: 0; list-style: none; }
.ur-comment { padding-left: 12px; border-left: 2px solid var(--brass-soft); }
.ur-comment-head { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 8px; font-size: 0.9rem; }
.ur-comment-head .ur-btn { margin-left: auto; padding: 3px 10px; font-size: 0.8rem; }
.ur-comment .ur-text { margin-top: 4px; font-size: 0.92rem; }
.ur-comment-form { padding: 10px; background: var(--surface-muted); }
.ur-visually-hidden {
  position: absolute;
  width: 1px;
  height: 1px;
  overflow: hidden;
  clip: rect(0 0 0 0);
  white-space: nowrap;
}
@media (max-width: 640px) {
  .user-reviews { padding: 14px 12px 16px; margin-inline: -4px; }
  .ur-summary { padding: 10px 12px; }
  .ur-summary .ur-score { font-size: 1.5rem; min-width: 3rem; }
  .ur-card { padding: 12px; }
  .ur-account { flex-direction: column; align-items: flex-start; }
  .ur-form-actions { flex-wrap: wrap; }
  .ur-form-buttons { width: 100%; }
  .ur-form-buttons .ur-btn { flex: 1; }
}
.acct-wrap {
  display: grid;
  gap: 20px;
  max-width: 48rem;
  margin-top: 18px;
}
.acct-body { display: grid; gap: 20px; }
.acct-card {
  display: grid;
  gap: 14px;
  padding: 20px 22px;
  background: var(--panel);
  border: 1px solid var(--line);
  border-radius: 2px;
}
.acct-danger {
  border-color: color-mix(in srgb, var(--danger) 45%, var(--line));
}
.acct-section { display: grid; gap: 14px; }
.acct-heading {
  margin: 0;
  font-size: 1.05rem;
  font-weight: 650;
  color: var(--ink);
}
.acct-copy, .acct-muted {
  margin: 0;
  font-size: 0.94rem;
  line-height: 1.55;
  color: var(--muted);
}
.acct-profile-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 14px;
}
.acct-profile-meta {
  display: grid;
  gap: 2px;
  margin-right: auto;
  min-width: 0;
}
.acct-avatar {
  width: 48px;
  height: 48px;
  border-radius: 999px;
  object-fit: cover;
  border: 1px solid var(--line);
  flex: none;
}
.acct-avatar-fallback {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  background: var(--surface-muted);
  color: var(--ink);
  font-weight: 650;
  font-size: 1.1rem;
}
.acct-form { display: grid; gap: 12px; max-width: 24rem; }
.acct-actions { display: flex; flex-wrap: wrap; align-items: center; gap: 10px; }
.acct-review-info { display: grid; gap: 4px; min-width: 0; }
.acct-game-link {
  color: var(--ink);
  font-weight: 650;
  text-decoration: none;
}
.acct-game-link:hover { color: var(--brass); text-decoration: underline; }
.acct-review-counts {
  margin: 0;
  font-size: 0.82rem;
  color: var(--muted);
}
.ur-btn-danger-solid {
  background: var(--danger);
  border-color: var(--danger);
  color: #fff;
}
.ur-btn-danger-solid:hover { opacity: 0.9; }
"#;

/// Public contact address shown on /about. `None` until an inbox exists.
const CONTACT_EMAIL: Option<&str> = Some("joeltondbrandao@freedxm.com");
/// Public GitHub profile linked from /about.
const GITHUB_URL: Option<&str> = Some("https://github.com/freedxmgxd");
/// AdSense publisher client (`ca-pub-…`). Loaded only after consent. Auto ads stay off.
#[allow(dead_code)]
const ADSENSE_CLIENT: Option<&str> = Some("ca-pub-5490722539415533");
#[allow(dead_code)]
const GA_MEASUREMENT_ID: Option<&str> = None;
/// Community API (Cloudflare Worker). User scores never feed the critic score or JSON-LD.
const USER_REVIEWS_API_BASE: &str = "https://sourcecritic-api.juniorzatchbel.workers.dev";
/// Public Turnstile site key; the secret lives only in the Worker.
const TURNSTILE_SITE_KEY: &str = "0x4AAAAAAG-eTLb2K3Irwtwr";
/// Served at `/assets/user-reviews.js`; the export writes it next to the HTML.
pub(crate) const USER_REVIEWS_JS: &str = include_str!("../../static/assets/user-reviews.js");
pub(crate) const USER_REVIEWS_JS_PATH: &str = "assets/user-reviews.js";
/// Served at `/assets/account.js`; the export writes it next to the HTML.
pub(crate) const ACCOUNT_JS: &str = include_str!("../../static/assets/account.js");
pub(crate) const ACCOUNT_JS_PATH: &str = "assets/account.js";
const PAGE_SIZE: usize = 50;
const DEFAULT_MIN_REVIEWS: i64 = 0;
/// The explicit 10+ filter still keeps a release from the last 30 days once it has 1 review.
const RECENT_LISTING_MIN: i64 = 10;
/// Side-rail display unit only. Fills the right column; main column width is unchanged.
/// Env `SOURCECRITIC_AD_HTML` overrides. At most once per browser hour.
#[allow(dead_code)]
const AD_HTML: Option<&str> = Some(
    r#"<ins class="adsbygoogle"
     style="display:block;width:100%;min-height:600px"
     data-ad-client="ca-pub-5490722539415533"
     data-ad-slot="8380670310"
     data-ad-format="vertical"
     data-full-width-responsive="false"></ins>"#,
);
const SITE_JS: &str = r#"
(function () {
  window.__scCoverFallback = function (img) {
    if (!img) return;
    var large = img.classList && img.classList.contains("cover-lg");
    var ph = document.createElement("span");
    ph.className = large ? "cover-ph cover-ph-lg" : "cover-ph";
    ph.setAttribute("aria-hidden", "true");
    var node = img.parentNode && img.parentNode.tagName === "PICTURE" ? img.parentNode : img;
    var frame = node && node.parentNode && node.parentNode.classList && node.parentNode.classList.contains("cover-frame")
      ? node.parentNode
      : null;
    if (frame) frame.replaceWith(ph);
    else if (node && node.parentNode) node.replaceWith(ph);
  };
  function num(el, key) {
    var v = el.getAttribute(key);
    return v == null || v === "" ? 0 : Number(v);
  }
  function text(el, key) {
    return (el.getAttribute(key) || "").toLowerCase();
  }
  function defaultDir(key) {
    return key === "title" || key === "name" ? "asc" : "desc";
  }
  function setCurrent(nav, key, dir) {
    if (!nav) return;
    nav.querySelectorAll("[data-sort]").forEach(function (btn) {
      if (btn.getAttribute("data-sort") === key) {
        btn.setAttribute("aria-current", "true");
        btn.setAttribute("data-dir", dir || defaultDir(key));
      } else {
        btn.removeAttribute("aria-current");
        btn.removeAttribute("data-dir");
      }
    });
  }
  function compareRows(a, b, mode, dir) {
    var sign = dir === "asc" ? 1 : -1;
    var cmp = 0;
    if (mode === "title" || mode === "name") cmp = text(a, "data-title").localeCompare(text(b, "data-title"));
    else if (mode === "reviews") cmp = num(a, "data-reviews") - num(b, "data-reviews");
    else if (mode === "mean") cmp = num(a, "data-mean") - num(b, "data-mean");
    else if (mode === "mu") cmp = num(a, "data-mu") - num(b, "data-mu");
    else if (mode === "mu_prime") cmp = num(a, "data-mu-prime") - num(b, "data-mu-prime");
    else if (mode === "z") cmp = num(a, "data-z") - num(b, "data-z");
    else if (mode === "score") cmp = num(a, "data-score") - num(b, "data-score");
    else if (mode === "released") {
      var aReleased = a.getAttribute("data-released") || "";
      var bReleased = b.getAttribute("data-released") || "";
      if (!aReleased && !bReleased) cmp = 0;
      else if (!aReleased) return 1;
      else if (!bReleased) return -1;
      else cmp = aReleased < bReleased ? -1 : aReleased > bReleased ? 1 : 0;
    }
    else if (mode === "newest") {
      var aReviewed = a.getAttribute("data-reviewed") || "";
      var bReviewed = b.getAttribute("data-reviewed") || "";
      if (!aReviewed && !bReviewed) cmp = 0;
      else if (!aReviewed) return 1;
      else if (!bReviewed) return -1;
      else cmp = aReviewed < bReviewed ? -1 : aReviewed > bReviewed ? 1 : 0;
    }
    if (cmp === 0 && mode !== "title" && mode !== "name") {
      return text(a, "data-title").localeCompare(text(b, "data-title"));
    }
    return sign * cmp;
  }
  function sortChildren(list, key, mode, dir) {
    dir = dir || defaultDir(key);
    var rows = Array.prototype.slice.call(list.children);
    rows.sort(function (a, b) { return compareRows(a, b, mode, dir); });
    rows.forEach(function (row) { list.appendChild(row); });
    setCurrent(list.parentElement.querySelector(".sort"), key, dir);
    if (list.id === "game-list") {
      list.querySelectorAll(".row").forEach(function (row) {
        var scoreEl = row.querySelector("[data-score-display]");
        var meanEl = row.querySelector("[data-mean-display]");
        var meta = row.querySelector("[data-score-meta]");
        if (!scoreEl || !meanEl || !meta) return;
        // Decision: sort by score highlights the SourceCritic score and puts the
        // simple mean in the subtitle. Sort by simple mean does the opposite.
        // The simple mean stays burgundy at regular weight; score-vs-mean tones
        // still apply when the score itself is the subtitle figure.
        var showMean = key === "mean";
        scoreEl.hidden = showMean;
        meanEl.hidden = !showMean;
        var score = num(row, "data-score");
        var mean = num(row, "data-mean");
        meta.innerHTML = showMean
          ? ("score " + colorFigure(score, mean, score, "score-compact score-meta-num"))
          : ("simple mean " + figure(mean, "score-compact score-meta-num"));
      });
      refreshRanks(list);
    }
    if (list.id === "game-reviews" || list.id === "outlet-reviews") {
      var showZ = key === "z";
      list.querySelectorAll(".review").forEach(function (row) {
        var scoreEl = row.querySelector("[data-score-display]");
        var zEl = row.querySelector("[data-z-display]");
        var zMeta = row.querySelector("[data-z-meta]");
        var scoreMeta = row.querySelector("[data-score-meta]");
        if (!scoreEl || !zEl || !zMeta || !scoreMeta) return;
        scoreEl.hidden = showZ;
        zEl.hidden = !showZ;
        zMeta.hidden = showZ;
        scoreMeta.hidden = !showZ;
      });
    }
  }
  // Decision: the number at rest is the integer. Hover and keyboard focus
  // reveal two decimal places on the headline, the subtitle, and the game page.
  function scoreParts(value) {
    var n = Number(value);
    if (!isFinite(n)) n = 0;
    var text = (Math.round(n * 100) / 100).toFixed(2).replace(/0+$/, "").replace(/\.$/, "");
    var dot = text.indexOf(".");
    if (dot < 0) return { text: text, html: '<span class="whole">' + text + "</span>" };
    return {
      text: text,
      html: '<span class="whole">' + text.slice(0, dot) + '</span><span class="frac">' + text.slice(dot) + "</span>"
    };
  }
  function figure(value, className) {
    var parts = scoreParts(value);
    return '<span class="' + className + '" title="' + parts.text + '">' + parts.html + "</span>";
  }
  function colorFigure(score, mean, value, className) {
    var html = figure(value, className);
    if (!isFinite(score) || !isFinite(mean) || score === mean) return html;
    var cls = score > mean ? "cmp-low" : "cmp-high";
    return '<span class="' + cls + '">' + html + "</span>";
  }
  function refreshRanks(list) {
    if (!list || list.id !== "game-list") return;
    var start = Number(list.getAttribute("data-rank-start") || "1");
    if (!(start >= 1)) start = 1;
    var rank = start;
    Array.prototype.forEach.call(list.children, function (row) {
      if (!row.classList || !row.classList.contains("row")) return;
      var el = row.querySelector(".row-rank");
      if (el) {
        el.textContent = String(rank);
        el.setAttribute("data-rank", String(rank));
      }
      row.classList.toggle("row-top", rank <= 3);
      rank += 1;
    });
  }
  function fold(value) {
    return (value || "").normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase();
  }
  function formState(form) {
    return {
      platform: (form.platform && form.platform.value) || "all",
      year: (form.year && form.year.value) || "all",
      min: String((form.min_reviews && form.min_reviews.value) || "0"),
      q: ((form.q && form.q.value) || "").trim(),
      sort: (form.getAttribute("data-sort") || "score"),
      dir: (form.getAttribute("data-dir") || defaultDir(form.getAttribute("data-sort") || "score"))
    };
  }
  function stateIsDefault(state) {
    return state.platform === "all" && state.year === "all" && state.min === "0" && !state.q && state.sort === "score" && state.dir !== "asc";
  }
  function filtersActive(form) {
    return !stateIsDefault(formState(form));
  }
  function currentPage() {
    var params = new URLSearchParams(location.search);
    var queryPage = Number(params.get("page"));
    if (queryPage >= 1) return queryPage;
    var match = (location.pathname || "").match(/\/page\/(\d+)\/?$/);
    return match ? Number(match[1]) : 1;
  }
  function browseUrl(state, page) {
    var params = new URLSearchParams();
    if (state.platform !== "all") params.set("platform", state.platform);
    if (state.year !== "all") params.set("year", state.year);
    if (state.min !== "0") params.set("min", state.min);
    if (state.sort && state.sort !== "score") params.set("sort", state.sort);
    if (state.dir && state.dir !== defaultDir(state.sort || "score")) params.set("dir", state.dir);
    if (state.q) params.set("q", state.q);
    var path = "/";
    if (stateIsDefault(state)) {
      if (page > 1) path = "/page/" + page + "/";
    } else if (page > 1) {
      params.set("page", String(page));
    }
    var qs = params.toString();
    return path + (qs ? "?" + qs : "");
  }
  function writeQuery(state, page) {
    history.replaceState(null, "", browseUrl(state, page || 1));
  }
  function readQuery(form) {
    var params = new URLSearchParams(location.search);
    if (form.platform && params.get("platform")) form.platform.value = params.get("platform");
    if (form.year && params.get("year")) form.year.value = params.get("year");
    var min = params.get("min") || params.get("min_reviews");
    if (form.min_reviews && min) form.min_reviews.value = min;
    if (params.get("q") && form.q) form.q.value = params.get("q");
    var sort = params.get("sort");
    if (sort) form.setAttribute("data-sort", sort);
    var dir = params.get("dir");
    form.setAttribute("data-dir", dir === "asc" || dir === "desc" ? dir : defaultDir(form.getAttribute("data-sort") || "score"));
  }
  function renderClient(games) {
    var list = document.getElementById("game-list");
    var form = document.getElementById("game-filters");
    var meta = document.getElementById("filter-meta");
    var reset = document.getElementById("filter-reset");
    var empty = document.getElementById("game-empty");
    var pager = document.getElementById("pager");
    if (!list || !form) return;
    var state = formState(form);
    var q = fold(state.q);
    function isRecent(game) {
      if (!game.released) return false;
      var then = Date.parse(game.released + "T00:00:00Z");
      if (!isFinite(then)) return false;
      var days = (Date.now() - then) / 86400000;
      return days >= 0 && days <= 30;
    }
    function passesMin(game, minReviews) {
      var n = Number(game.reviews || 0);
      if (!(minReviews > 0) || n >= minReviews) return true;
      return String(minReviews) === "10" && isRecent(game) && n >= 3;
    }
    var minReviews = Number(state.min || 0);
    var matched = games.filter(function (game) {
      if (state.platform !== "all" && (game.platforms || []).indexOf(state.platform) === -1) return false;
      if (state.year !== "all" && String(game.year || "") !== state.year) return false;
      if (!passesMin(game, minReviews)) return false;
      if (q && fold(game.title).indexOf(q) === -1) return false;
      return true;
    });
    var sort = state.sort || "score";
    var dir = state.dir || defaultDir(sort);
    var sign = dir === "asc" ? 1 : -1;
    matched.sort(function (a, b) {
      var cmp = 0;
      if (sort === "title") cmp = fold(a.title).localeCompare(fold(b.title));
      else if (sort === "reviews") cmp = Number(a.reviews) - Number(b.reviews);
      else if (sort === "mean") cmp = Number(a.mean) - Number(b.mean);
      else if (sort === "released") {
        var aReleased = a.released ? String(a.released) : "";
        var bReleased = b.released ? String(b.released) : "";
        if (!aReleased && !bReleased) cmp = 0;
        else if (!aReleased) return 1;
        else if (!bReleased) return -1;
        else cmp = aReleased < bReleased ? -1 : aReleased > bReleased ? 1 : 0;
      }
      else cmp = Number(a.score) - Number(b.score);
      if (cmp === 0) return fold(a.title).localeCompare(fold(b.title));
      return sign * cmp;
    });
    var pageSize = 50;
    var page = Math.max(1, currentPage());
    var pages = Math.max(1, Math.ceil(matched.length / pageSize));
    if (page > pages) page = pages;
    var slice = matched.slice((page - 1) * pageSize, page * pageSize);
    var html = "";
    slice.forEach(function (game, index) {
      var score = Number(game.score) || 0;
      var mean = Number(game.mean) || 0;
      var showMean = sort === "mean";
      var nReviews = Number(game.reviews) || 0;
      var provisional = nReviews > 0 && nReviews < 10
        ? "<span class=\"provisional\">provisional score</span>"
        : "";
      var bits = "";
      if (game.year) bits += game.year;
      if (game.platform_labels) bits += (bits ? " · " : "") + game.platform_labels;
      var headline = figure(showMean ? mean : score, "score score-compact");
      var subtitle = showMean
        ? ("score " + colorFigure(score, mean, score, "score-compact score-meta-num"))
        : ("simple mean " + figure(mean, "score-compact score-meta-num"));
      var title = String(game.title || "").replace(/[&<>"]/g, function (ch) {
        return ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[ch];
      });
      var rank = (page - 1) * pageSize + index + 1;
      var topClass = rank <= 3 ? " row-top" : "";
      var cover = game.cover
        ? '<span class="cover-frame"><img class="cover" src="' + game.cover + '" alt="" width="56" height="75" loading="lazy" onerror="window.__scCoverFallback&&window.__scCoverFallback(this)"></span>'
        : '<span class="cover-ph" aria-hidden="true"></span>';
      var releasedAttr = game.released ? String(game.released).replace(/"/g, "") : "";
      html += '<a class="row' + topClass + '" href="/game/' + game.slug + '/" data-score="' + score + '" data-mean="' + mean + '" data-reviews="' + (Number(game.reviews) || 0) + '" data-title="' + title + '" data-released="' + releasedAttr + '"><span class="meta">' +
        '<span class="row-rank" data-rank="' + rank + '" aria-hidden="true">' + rank + '</span>' +
        cover +
        '<span class="title-block"><strong>' + title + '</strong><small><span class="row-secondary" data-score-meta>' +
        subtitle + '</span><span class="row-dot row-secondary"> · </span><span class="row-count">' +
        game.reviews + (Number(game.reviews) === 1 ? ' review' : ' reviews') + '</span>' + (bits ? '<span class="row-secondary"> · ' + bits + '</span>' : '') +
        '</small>' + provisional + '</span></span>' +
        (showMean
          ? '<span data-score-display hidden></span><span data-mean-display>' + headline + '</span>'
          : '<span data-score-display>' + headline + '</span><span data-mean-display hidden></span>') +
        '</a>';
      if ((index + 1) % 25 === 0) html += window.__scAdInlist || "";
    });
    list.innerHTML = html;
    list.setAttribute("data-client", "1");
    list.setAttribute("data-total", String(matched.length));
    list.setAttribute("data-rank-start", String(matched.length ? (page - 1) * pageSize + 1 : 1));
    if (meta) {
      var start = matched.length ? (page - 1) * pageSize + 1 : 0;
      var end = Math.min(page * pageSize, matched.length);
      meta.textContent = "Showing " + start + "–" + end + " of " + matched.length + " games.";
    }
    if (empty) empty.hidden = matched.length !== 0;
    if (reset) reset.hidden = !filtersActive(form);
    if (pager) {
      if (pages < 2) {
        pager.hidden = true;
      } else {
        pager.hidden = false;
        var prev = page > 1
          ? '<a href="' + browseUrl(state, page - 1).replace(/&/g, "&amp;") + '" data-page="' + (page - 1) + '" rel="prev">Previous</a>'
          : "";
        var next = page < pages
          ? '<a href="' + browseUrl(state, page + 1).replace(/&/g, "&amp;") + '" data-page="' + (page + 1) + '" rel="next">Next</a>'
          : "";
        pager.innerHTML = prev + "<span>Page " + page + " of " + pages + "</span>" + next;
      }
    }
  }
  function ensureIndex() {
    if (window.__scGames) return Promise.resolve(window.__scGames);
    if (window.__scGamesLoading) return window.__scGamesLoading;
    window.__scGamesLoading = fetch("/games-index.json")
      .then(function (response) { return response.json(); })
      .then(function (games) {
        window.__scGames = games;
        return games;
      })
      .catch(function () { return []; });
    return window.__scGamesLoading;
  }
  function syncBrowse(page) {
    var form = document.getElementById("game-filters");
    if (!form) return;
    var state = formState(form);
    var nextPage = typeof page === "number" && page >= 1 ? page : 1;
    if (stateIsDefault(state)) {
      var list = document.getElementById("game-list");
      if (list && list.getAttribute("data-client") === "1") {
        location.href = "/";
        return;
      }
      var reset = document.getElementById("filter-reset");
      if (reset) reset.hidden = true;
      writeQuery(state, 1);
      return;
    }
    writeQuery(state, nextPage);
    ensureIndex().then(renderClient);
  }
  function resetGameFilters() {
    var form = document.getElementById("game-filters");
    if (!form) return;
    if (form.platform) form.platform.value = "all";
    if (form.year) form.year.value = "all";
    if (form.min_reviews) form.min_reviews.value = "0";
    if (form.q) form.q.value = "";
    form.setAttribute("data-sort", "score");
    form.setAttribute("data-dir", "desc");
    var nav = document.querySelector(".browse-toolbar .sort");
    setCurrent(nav, "score", "desc");
    syncBrowse();
  }
  function bindOutletSearch() {
    var form = document.getElementById("outlet-search");
    var list = document.getElementById("outlet-list");
    if (!form || !list) return;
    var input = form.querySelector("input[type='search']");
    var empty = document.getElementById("outlet-empty");
    var meta = document.getElementById("outlet-search-meta");
    function apply() {
      var q = fold((input ? input.value : "").trim());
      var shown = 0;
      var total = 0;
      Array.prototype.forEach.call(list.children, function (row) {
        if (!row.classList || !row.classList.contains("row")) return;
        total += 1;
        var name = fold(row.getAttribute("data-title") || "");
        var match = !q || name.indexOf(q) !== -1;
        row.hidden = !match;
        if (match) shown += 1;
      });
      if (empty) empty.hidden = shown !== 0;
      if (meta) {
        if (!q) {
          meta.hidden = true;
          meta.textContent = "";
        } else {
          meta.hidden = false;
          meta.textContent = "Showing " + shown + " of " + total + (total === 1 ? " outlet." : " outlets.");
        }
      }
    }
    if (input) input.addEventListener("input", apply);
    form.addEventListener("submit", function (ev) {
      ev.preventDefault();
      apply();
    });
  }
  function bindSort(listId, defaultKey) {
    var list = document.getElementById(listId);
    if (!list) return;
    var root = list.closest("section, main, body") || document;
    var nav = list.parentElement && list.parentElement.querySelector(".sort");
    if (!nav) nav = root.querySelector(".sort");
    if (!nav) return;
    nav.addEventListener("click", function (ev) {
      var btn = ev.target.closest("[data-sort]");
      if (!btn || !nav.contains(btn)) return;
      ev.preventDefault();
      var key = btn.getAttribute("data-sort") || defaultKey;
      var dir = defaultDir(key);
      if (btn.getAttribute("aria-current") === "true") {
        dir = btn.getAttribute("data-dir") === "asc" ? "desc" : "asc";
      }
      if (listId === "game-list") {
        var form = document.getElementById("game-filters");
        if (form) {
          form.setAttribute("data-sort", key);
          form.setAttribute("data-dir", dir);
        }
        setCurrent(nav, key, dir);
        syncBrowse();
        return;
      }
      sortChildren(list, key, key, dir);
    });
    if (listId !== "game-list") {
      var current = nav.querySelector("[aria-current='true']");
      var key = current ? current.getAttribute("data-sort") : defaultKey;
      var dir = current && current.getAttribute("data-dir") || defaultDir(key);
      sortChildren(list, key, key, dir);
    }
  }
  function bindBestMenu() {
    var drop = document.querySelector(".nav-drop");
    if (!drop) return;
    var toggle = drop.querySelector(".nav-drop-toggle");
    if (!toggle) return;
    var hover = window.matchMedia("(hover: hover) and (pointer: fine)").matches;
    if (hover) return;
    toggle.addEventListener("click", function (ev) {
      if (drop.classList.contains("open")) return;
      ev.preventDefault();
      drop.classList.add("open");
    });
    document.addEventListener("click", function (ev) {
      if (!drop.contains(ev.target)) drop.classList.remove("open");
    });
  }
  function bindNavToggle() {
    var header = document.querySelector("header");
    var btn = document.querySelector(".nav-toggle");
    var nav = document.getElementById("site-nav");
    if (!header || !btn || !nav) return;
    function setOpen(open) {
      header.classList.toggle("is-nav-open", open);
      btn.setAttribute("aria-expanded", open ? "true" : "false");
      if (!open) {
        var drop = header.querySelector(".nav-drop");
        if (drop) drop.classList.remove("open");
      }
    }
    btn.addEventListener("click", function (ev) {
      ev.stopPropagation();
      setOpen(!header.classList.contains("is-nav-open"));
    });
    document.addEventListener("click", function (ev) {
      if (!header.classList.contains("is-nav-open")) return;
      if (header.contains(ev.target)) return;
      setOpen(false);
    });
    document.addEventListener("keydown", function (ev) {
      if (ev.key === "Escape") setOpen(false);
    });
    window.addEventListener("resize", function () {
      if (window.matchMedia("(min-width: 768px)").matches) setOpen(false);
    });
  }
  function bindPortFilter() {
    var list = document.getElementById("game-reviews");
    var bar = document.getElementById("port-filter");
    var meta = document.getElementById("port-filter-meta");
    if (!list || !bar) return;
    function apply(port) {
      function consider(row) {
        var plats = (row.getAttribute("data-platforms") || "").split(/\s+/).filter(Boolean);
        var ok = port === "all" || plats.indexOf(port) !== -1;
        row.hidden = !ok;
      }
      Array.prototype.forEach.call(list.querySelectorAll(".review"), consider);
      var notes = document.getElementById("unscored-reviews");
      if (notes) Array.prototype.forEach.call(notes.querySelectorAll(".unscored"), consider);
      var active = null;
      Array.prototype.forEach.call(bar.querySelectorAll("[data-port]"), function (btn) {
        var on = btn.getAttribute("data-port") === port;
        btn.setAttribute("aria-pressed", on ? "true" : "false");
        if (on) active = btn;
      });
      if (meta && active) {
        var label = port === "all" ? "All platforms" : (active.querySelector(".port-name") || {}).textContent || port;
        var count = active.getAttribute("data-count") || "0";
        meta.textContent = label + " · " + count + (count === "1" ? " review" : " reviews");
      }
    }
    bar.addEventListener("click", function (ev) {
      var btn = ev.target.closest("[data-port]");
      if (!btn || !bar.contains(btn)) return;
      apply(btn.getAttribute("data-port") || "all");
    });
    apply("all");
  }
  document.addEventListener("DOMContentLoaded", function () {
    var form = document.getElementById("game-filters");
    if (form) {
      readQuery(form);
      form.addEventListener("submit", function (ev) { ev.preventDefault(); syncBrowse(1); });
      form.addEventListener("change", function () { syncBrowse(1); });
      form.addEventListener("input", function () { syncBrowse(1); });
    }
    document.addEventListener("click", function (ev) {
      var link = ev.target.closest && ev.target.closest("[id=pager] a");
      if (!link) return;
      var filters = document.getElementById("game-filters");
      if (!filters || stateIsDefault(formState(filters))) return;
      ev.preventDefault();
      var explicit = Number(link.getAttribute("data-page"));
      var target = explicit >= 1 ? explicit : currentPage() + (link.getAttribute("rel") === "prev" ? -1 : 1);
      syncBrowse(Math.max(1, target));
    });
    var reset = document.getElementById("filter-reset");
    if (reset) reset.addEventListener("click", resetGameFilters);
    bindSort("game-list", "score");
    bindSort("outlet-list", "reviews");
    bindOutletSearch();
    bindSort("game-reviews", "name");
    bindSort("outlet-reviews", "name");
    bindPortFilter();
    bindBestMenu();
    bindNavToggle();
    if (form && !stateIsDefault(formState(form))) syncBrowse(currentPage());
    document.querySelectorAll("[data-copy]").forEach(function (btn) {
      btn.addEventListener("click", function () {
        var value = btn.getAttribute("data-copy") || "";
        if (!value || !navigator.clipboard) return;
        navigator.clipboard.writeText(value).then(function () {
          var prev = btn.textContent;
          btn.textContent = "Copied";
          setTimeout(function () { btn.textContent = prev; }, 1200);
        });
      });
    });
    initConsent();
  });
  var CONSENT_TTL_MS = 365 * 24 * 60 * 60 * 1000;
  function consentGtag() {
    window.dataLayer = window.dataLayer || [];
    function gtag(){ window.dataLayer.push(arguments); }
    window.gtag = window.gtag || gtag;
    return window.gtag;
  }
  function consentUpdate(granted) {
    var value = granted ? "granted" : "denied";
    consentGtag()("consent", "update", {
      ad_storage: value,
      ad_user_data: value,
      ad_personalization: value,
      analytics_storage: value
    });
  }
  function saveConsent(status) {
    try {
      localStorage.setItem("sc_consent", status + "|" + new Date().toISOString());
    } catch (e) {}
  }
  function readConsent() {
    try {
      var raw = localStorage.getItem("sc_consent");
      if (!raw) return null;
      var status = raw;
      var when = NaN;
      var pipe = raw.indexOf("|");
      if (pipe >= 0) {
        status = raw.slice(0, pipe);
        when = Date.parse(raw.slice(pipe + 1));
      } else if (raw === "granted" || raw === "denied" || raw === "npa") {
        when = Date.now();
        status = raw === "npa" ? "denied" : raw;
        saveConsent(status);
      } else {
        return null;
      }
      if (status !== "granted" && status !== "denied") return null;
      if (!isFinite(when) || Date.now() - when > CONSENT_TTL_MS) return null;
      return status;
    } catch (e) {
      return null;
    }
  }
  function hideAds() {
    document.querySelectorAll(".ad-unit").forEach(function (unit) {
      unit.hidden = true;
      unit.classList.add("is-empty");
      unit.classList.remove("is-loaded");
    });
  }
  function setBannerVisible(banner, visible) {
    if (!banner) return;
    if (visible) {
      document.documentElement.classList.remove("sc-consent-set");
      banner.hidden = false;
    } else {
      document.documentElement.classList.add("sc-consent-set");
      banner.hidden = true;
    }
  }
  function setAdLoaded(unit, loaded) {
    if (!unit) return;
    if (loaded) {
      unit.classList.add("is-loaded");
      unit.classList.remove("is-empty");
      unit.hidden = false;
    } else {
      unit.classList.remove("is-loaded");
      unit.classList.add("is-empty");
      unit.hidden = true;
    }
  }
  function markUnfilledAds(units) {
    Array.prototype.forEach.call(units, function (unit) {
      var ins = unit.querySelector("ins.adsbygoogle");
      var status = ins && ins.getAttribute("data-ad-status");
      if (status === "filled") setAdLoaded(unit, true);
      else if (status !== "filled") setAdLoaded(unit, false);
    });
  }
  function watchAdStatus(unit) {
    var ins = unit.querySelector("ins.adsbygoogle");
    if (!ins) {
      setAdLoaded(unit, false);
      return;
    }
    function applyStatus() {
      var status = ins.getAttribute("data-ad-status");
      if (status === "filled") setAdLoaded(unit, true);
      else if (status === "unfilled") setAdLoaded(unit, false);
    }
    var obs = new MutationObserver(applyStatus);
    obs.observe(ins, { attributes: true, attributeFilter: ["data-ad-status"] });
    applyStatus();
    window.setTimeout(function () {
      if (ins.getAttribute("data-ad-status") !== "filled") setAdLoaded(unit, false);
    }, 4000);
  }
  function loadAds() {
    var mode = readConsent();
    if (mode !== "granted") return;
    var units = document.querySelectorAll(".ad-unit");
    if (!units.length) return;
    var client = units[0].getAttribute("data-ad-client") || "";
    function fill() {
      try {
        window.adsbygoogle = window.adsbygoogle || [];
        window.adsbygoogle.push({
          google_ad_client: client,
          enable_page_level_ads: false
        });
        Array.prototype.forEach.call(units, function (unit) {
          if (unit.querySelector(".adsbygoogle")) window.adsbygoogle.push({});
          watchAdStatus(unit);
        });
      } catch (e) {
        markUnfilledAds(units);
      }
    }
    var ga = document.body && document.body.getAttribute("data-ga");
    if (ga && !window.__scGaLoaded) {
      window.__scGaLoaded = true;
      var g = document.createElement("script");
      g.async = true;
      g.src = "https://www.googletagmanager.com/gtag/js?id=" + encodeURIComponent(ga);
      document.head.appendChild(g);
      window.dataLayer = window.dataLayer || [];
      function gtag(){ window.dataLayer.push(arguments); }
      gtag("js", new Date());
      gtag("config", ga, { anonymize_ip: true });
    }
    if (!client) {
      markUnfilledAds(units);
      return;
    }
    if (window.__scAdsScriptLoading) {
      window.__scAdsScriptLoading.then(fill);
      return;
    }
    window.__scAdsScriptLoading = new Promise(function (resolve) {
      var s = document.createElement("script");
      s.async = true;
      s.crossOrigin = "anonymous";
      s.src = "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js?client=" + encodeURIComponent(client);
      s.onload = function () { resolve(); };
      s.onerror = function () {
        markUnfilledAds(units);
        resolve();
      };
      document.head.appendChild(s);
    });
    window.__scAdsScriptLoading.then(fill);
  }
  function initConsent() {
    var banner = document.getElementById("cookie-banner");
    var saved = readConsent();
    if (saved === "granted") {
      setBannerVisible(banner, false);
      loadAds();
      wireConsentControls(banner);
      return;
    }
    if (saved === "denied") {
      setBannerVisible(banner, false);
      hideAds();
      wireConsentControls(banner);
      return;
    }
    setBannerVisible(banner, true);
    wireConsentControls(banner);
  }
  function wireConsentControls(banner) {
    if (banner && !banner.__scBound) {
      banner.__scBound = true;
      var accept = document.getElementById("cookie-accept");
      var reject = document.getElementById("cookie-reject");
      if (accept) accept.addEventListener("click", function () {
        saveConsent("granted");
        setBannerVisible(banner, false);
        consentUpdate(true);
        loadAds();
      });
      if (reject) reject.addEventListener("click", function () {
        saveConsent("denied");
        setBannerVisible(banner, false);
        consentUpdate(false);
        hideAds();
      });
    }
    var settings = document.getElementById("cookie-settings");
    if (settings && !settings.__scBound) {
      settings.__scBound = true;
      settings.addEventListener("click", function (ev) {
        ev.preventDefault();
        setBannerVisible(banner, true);
      });
    }
  }
  function initWeekCarousel() {
    var root = document.getElementById("week-carousel");
    if (!root || root.__scWeekBound) return;
    root.__scWeekBound = true;
    var tabs = Array.prototype.slice.call(root.querySelectorAll("[data-week-day]"));
    var slides = Array.prototype.slice.call(root.querySelectorAll("[data-week-slide]"));
    if (!tabs.length || !slides.length) return;
    function show(index) {
      index = ((index % 7) + 7) % 7;
      root.setAttribute("data-active-day", String(index));
      tabs.forEach(function (tab, i) {
        var on = i === index;
        tab.setAttribute("aria-selected", on ? "true" : "false");
        tab.tabIndex = on ? 0 : -1;
      });
      slides.forEach(function (slide, i) {
        slide.hidden = i !== index;
      });
    }
    var start = Number(root.getAttribute("data-active-day") || "0");
    show(start);
    tabs.forEach(function (tab, i) {
      tab.addEventListener("click", function () { show(i); });
    });
    var prev = root.querySelector("[data-week-prev]");
    var next = root.querySelector("[data-week-next]");
    if (prev) prev.addEventListener("click", function () {
      show(Number(root.getAttribute("data-active-day") || "0") - 1);
    });
    if (next) next.addEventListener("click", function () {
      show(Number(root.getAttribute("data-active-day") || "0") + 1);
    });
  }
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", initWeekCarousel);
  } else {
    initWeekCarousel();
  }
})();
"#;

#[derive(Clone, Copy)]
enum Section {
    Games,
    Outlets,
    Score,
    About,
    Other,
}

#[derive(Debug, Deserialize)]
pub(super) struct SortQuery {
    #[serde(default)]
    sort: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(super) struct GameListQuery {
    #[serde(default)]
    sort: Option<String>,
    #[serde(default)]
    platform: Option<String>,
    #[serde(default)]
    year: Option<String>,
    #[serde(default, alias = "min")]
    min_reviews: Option<i64>,
    #[serde(default)]
    page: Option<u32>,
}

#[derive(Debug, Clone)]
struct GameFilters {
    platform: String,
    year: String,
    min_reviews: i64,
}

pub(super) async fn home(
    State(state): State<AppState>,
    Query(query): Query<GameListQuery>,
) -> impl IntoResponse {
    let (games, recent_reviews) = {
        let db = match lock(&state) {
            Ok(db) => db,
            Err(_) => return internal("lock poisoned".to_string()),
        };
        match load_home_catalog(&db) {
            Ok(loaded) => loaded,
            Err(error) => return internal(error),
        }
    };
    let sort = normalize_game_sort(query.sort.as_deref());
    let filters = normalize_game_filters(&query);
    let page = query.page.unwrap_or(1).max(1) as usize;
    render_games_page(games, sort, &filters, page, None, &recent_reviews)
}

pub(super) async fn games_index(State(state): State<AppState>) -> impl IntoResponse {
    let games = {
        let db = match lock(&state) {
            Ok(db) => db,
            Err(_) => return internal("lock poisoned".to_string()).into_response(),
        };
        match db.list_games() {
            Ok(games) => games,
            Err(error) => return internal(error.to_string()).into_response(),
        }
    };
    (
        StatusCode::OK,
        [(axum::http::header::CONTENT_TYPE, "application/json")],
        games_index_json(&games),
    )
        .into_response()
}

pub(super) async fn rss_feed(State(state): State<AppState>) -> impl IntoResponse {
    let xml = {
        let db = match lock(&state) {
            Ok(db) => db,
            Err(_) => return internal("lock poisoned".to_string()).into_response(),
        };
        match build_rss_feed(&db) {
            Ok(xml) => xml,
            Err(error) => return internal(error).into_response(),
        }
    };
    (
        StatusCode::OK,
        [(
            axum::http::header::CONTENT_TYPE,
            "application/rss+xml; charset=utf-8",
        )],
        xml,
    )
        .into_response()
}

fn publish_nav_from_state(state: &AppState) {
    let Ok(db) = lock(state) else {
        return;
    };
    let Ok(games) = db.list_games() else {
        return;
    };
    publish_best_nav(&games);
}

pub(super) async fn privacy(State(state): State<AppState>) -> impl IntoResponse {
    publish_nav_from_state(&state);
    ok_seo(
        Section::Other,
        "Privacy policy | SourceCritic",
        &legal_page(true),
        "/privacy/",
        "What SourceCritic collects, how AdSense and Analytics cookies work, and your LGPD rights.",
    )
}

pub(super) async fn terms(State(state): State<AppState>) -> impl IntoResponse {
    publish_nav_from_state(&state);
    ok_seo(
        Section::Other,
        "Terms of use | SourceCritic",
        &legal_page(false),
        "/terms/",
        "Terms for using SourceCritic. Reviews belong to the outlets that published them.",
    )
}

pub(super) async fn account(State(state): State<AppState>) -> impl IntoResponse {
    publish_nav_from_state(&state);
    document(
        Section::Other,
        "Account | SourceCritic",
        &account_page(),
        Some("/account/"),
        &account_seo(),
    )
}

pub(super) async fn most_divisive(State(state): State<AppState>) -> impl IntoResponse {
    discovery_response(state, "most-divisive/index.html").await
}

pub(super) async fn disagreements(State(state): State<AppState>) -> impl IntoResponse {
    discovery_response(state, "disagreements/index.html").await
}

pub(super) async fn outlet_ranking(State(state): State<AppState>) -> impl IntoResponse {
    discovery_response(state, "outlets/ranking/index.html").await
}

pub(super) async fn best_index(State(state): State<AppState>) -> impl IntoResponse {
    discovery_response(state, "best/index.html").await
}

pub(super) async fn best_platform(
    State(state): State<AppState>,
    Path(platform): Path<String>,
) -> impl IntoResponse {
    discovery_response(state, &format!("best/{platform}/index.html")).await
}

pub(super) async fn best_of(
    State(state): State<AppState>,
    Path((platform, year)): Path<(String, String)>,
) -> impl IntoResponse {
    discovery_response(state, &format!("best/{platform}/{year}/index.html")).await
}

pub(super) async fn releases(State(state): State<AppState>) -> impl IntoResponse {
    release_response(state, "releases/index.html").await
}

pub(super) async fn releases_week(
    State(state): State<AppState>,
    Path(stamp): Path<String>,
) -> impl IntoResponse {
    release_response(state, &format!("releases/{stamp}/index.html")).await
}

async fn release_response(state: AppState, file: &str) -> axum::response::Response {
    let games = {
        let db = match lock(&state) {
            Ok(db) => db,
            Err(_) => return internal("lock poisoned".to_string()).into_response(),
        };
        match db.list_games() {
            Ok(games) => games,
            Err(error) => return internal(error.to_string()).into_response(),
        }
    };
    publish_best_nav(
        &games
            .iter()
            .filter(|game| withhold_page(game).is_none())
            .cloned()
            .collect::<Vec<_>>(),
    );
    match release_pages(&games)
        .into_iter()
        .find(|(path, _)| path == file)
    {
        Some((_, html)) => {
            if let Some(target) = refresh_target(&html) {
                return (
                    StatusCode::MOVED_PERMANENTLY,
                    [(axum::http::header::LOCATION, target)],
                )
                    .into_response();
            }
            (StatusCode::OK, Html(html)).into_response()
        }
        None => (
            StatusCode::NOT_FOUND,
            document(
                Section::Other,
                "Not found",
                "<h1 class=\"page\">Page not found.</h1>",
                None,
                &Seo::default(),
            ),
        )
            .into_response(),
    }
}

async fn discovery_response(state: AppState, file: &str) -> axum::response::Response {
    let (games, outlets) = {
        let db = match lock(&state) {
            Ok(db) => db,
            Err(_) => return internal("lock poisoned".to_string()).into_response(),
        };
        match (db.list_games(), db.list_outlets()) {
            (Ok(mut games), Ok(mut outlets)) => {
                outlets.retain(|outlet| is_public_outlet(&outlet.slug));
                games.retain(|game| withhold_page(game).is_none());
                (games, outlets)
            }
            (Err(error), _) | (_, Err(error)) => return internal(error.to_string()).into_response(),
        }
    };
    publish_best_nav(&games);
    match discovery_pages(&games, &outlets)
        .into_iter()
        .find(|(path, _)| path == file)
    {
        Some((_, html)) => {
            if let Some(target) = refresh_target(&html) {
                return (
                    StatusCode::MOVED_PERMANENTLY,
                    [(axum::http::header::LOCATION, target)],
                )
                    .into_response();
            }
            (StatusCode::OK, Html(html)).into_response()
        }
        None => (
            StatusCode::NOT_FOUND,
            document(
                Section::Other,
                "Not found",
                "<h1 class=\"page\">Page not found.</h1>",
                None,
                &Seo::default(),
            ),
        )
            .into_response(),
    }
}

fn ok_seo(
    section: Section,
    title: &str,
    body: &str,
    path: &str,
    description: &str,
) -> (StatusCode, Html<String>) {
    (
        StatusCode::OK,
        document(
            section,
            title,
            body,
            Some(path),
            &Seo {
                description: description.to_string(),
                ..Seo::default()
            },
        ),
    )
}

pub(super) async fn home_page(
    State(state): State<AppState>,
    Path(page): Path<u32>,
    Query(query): Query<GameListQuery>,
) -> impl IntoResponse {
    let (games, recent_reviews) = {
        let db = match lock(&state) {
            Ok(db) => db,
            Err(_) => return internal("lock poisoned".to_string()),
        };
        match load_home_catalog(&db) {
            Ok(loaded) => loaded,
            Err(error) => return internal(error),
        }
    };
    let sort = normalize_game_sort(query.sort.as_deref());
    let filters = normalize_game_filters(&query);
    render_games_page(
        games,
        sort,
        &filters,
        page.max(1) as usize,
        None,
        &recent_reviews,
    )
}

fn load_home_catalog(
    db: &crate::db::Database,
) -> Result<(Vec<GameView>, Vec<RecentReviewView>), String> {
    let games = db.list_games().map_err(|error| error.to_string())?;
    let recent_reviews = db
        .recent_dated_reviews(RECENTLY_REVIEWED_CAP, RECENTLY_REVIEWED_PER_GAME)
        .map_err(|error| error.to_string())?;
    Ok((games, recent_reviews))
}

fn render_games_page(
    mut games: Vec<GameView>,
    sort: &str,
    filters: &GameFilters,
    page: usize,
    path_override: Option<&str>,
    recent_reviews: &[RecentReviewView],
) -> (StatusCode, Html<String>) {
    let week_source = games.clone();
    games.retain(|game| withhold_page(game).is_none());
    publish_best_nav(&games);
    let platforms = collect_platforms(&games);
    let years = collect_years(&games);
    let catalog_total = games.len();
    sort_games(&mut games, sort);
    let filtered: Vec<GameView> = games
        .into_iter()
        .filter(|game| game_matches(game, filters))
        .collect();
    let filtered_total = filtered.len();
    let page_count = filtered_total.div_ceil(PAGE_SIZE).max(1);
    if page > page_count && filtered_total > 0 {
        return (
            StatusCode::NOT_FOUND,
            document(
                Section::Other,
                "Not found",
                "<h1 class=\"page\">Page not found.</h1>",
                None,
                &Seo::default(),
            ),
        );
    }
    let start = (page - 1).saturating_mul(PAGE_SIZE).min(filtered_total);
    let end = (start + PAGE_SIZE).min(filtered_total);
    let slice = if filtered_total == 0 {
        &filtered[..]
    } else {
        &filtered[start..end]
    };
    let path = path_override
        .map(|value| value.to_string())
        .unwrap_or_else(|| page_href(page));
    let title = if page <= 1 {
        "SourceCritic: critic scores and reviews"
    } else {
        "SourceCritic: critic scores and reviews"
    };
    let description = format!(
        "Critic scores for {filtered_total} games, adjusted for each outlet's habit. Page {page} of {page_count}."
    );
    (
        StatusCode::OK,
        document(
            Section::Games,
            title,
            &game_list(
                slice,
                sort,
                filters,
                &platforms,
                &years,
                catalog_total,
                filtered_total,
                page,
                page_count,
                Some(&week_source),
                Some(recent_reviews),
            ),
            Some(&path),
            &Seo {
                description,
                image: Some(format!("{SITE_URL}/og-default.png")),
                json_ld: item_list_json("SourceCritic games", slice),
                extra_head: pager_head(page, page_count),
            },
        ),
    )
}

pub(super) async fn game(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    Query(query): Query<SortQuery>,
) -> impl IntoResponse {
    let loaded = {
        let db = match lock(&state) {
            Ok(db) => db,
            Err(_) => return internal("lock poisoned".to_string()),
        };
        let mut games = match db.list_games() {
            Ok(games) => games,
            Err(error) => return internal(error.to_string()),
        };
        let found = match db.get_game(&slug) {
            Ok(game) => game.or_else(|| {
                games
                    .iter()
                    .find(|game| public_slug(&game.slug, &game.title) == slug)
                    .cloned()
            }),
            Err(error) => return internal(error.to_string()),
        };
        sort_games(&mut games, "score");
        (found, games)
    };
    let (found, games) = loaded;
    let listed: Vec<GameView> = games
        .iter()
        .filter(|game| withhold_page(game).is_none())
        .cloned()
        .collect();
    publish_best_nav(&listed);
    let Some(mut game) = found else {
        return (
            StatusCode::NOT_FOUND,
            document(
                Section::Other,
                "Not found",
                "<h1 class=\"page\">Game not found.</h1>",
                None,
                &Seo::default(),
            ),
        );
    };
    let sort = normalize_review_sort(query.sort.as_deref());
    sort_game_reviews(&mut game.reviews, sort, game.mu_global);
    let catalog = best_catalog(&listed);
    let slugs = published_slugs(&games);
    let ctx = PageCtx {
        games: &listed,
        catalog: &catalog,
        slugs: &slugs,
    };
    let public = published_slug(&game, &ctx);
    let path = format!("/game/{public}/");
    let scored = game.reviews.iter().filter(|review| counts_for_score(review)).count();
    let title_score = if under_review_floor(&game) {
        None
    } else {
        adjusted_score(&game)
    };
    (
        StatusCode::OK,
        document(
            Section::Other,
            &super::consensus::game_document_title(&game.title, title_score, scored),
            &game_page(&game, sort, &ctx),
            Some(&path),
            &game_seo(&game, &public),
        ),
    )
}

pub(super) async fn method(State(state): State<AppState>) -> impl IntoResponse {
    publish_nav_from_state(&state);
    ok(Section::Score, "The score", &method_page())
}

pub(super) async fn about(State(state): State<AppState>) -> impl IntoResponse {
    publish_nav_from_state(&state);
    ok(Section::About, "About", &about_page())
}

pub(super) async fn outlets(
    State(state): State<AppState>,
    Query(query): Query<SortQuery>,
) -> impl IntoResponse {
    let mut outlets = {
        let db = match lock(&state) {
            Ok(db) => db,
            Err(_) => return internal("lock poisoned".to_string()),
        };
        if let Ok(games) = db.list_games() {
            publish_best_nav(&games);
        }
        match db.list_outlets() {
            Ok(outlets) => outlets,
            Err(error) => return internal(error.to_string()),
        }
    };
    let sort = normalize_outlet_sort(query.sort.as_deref());
    sort_outlets(&mut outlets, sort);
    ok(Section::Outlets, "Outlets", &outlet_list(&outlets, sort))
}

pub(super) async fn outlet(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    Query(query): Query<SortQuery>,
) -> impl IntoResponse {
    let loaded = {
        let db = match lock(&state) {
            Ok(db) => db,
            Err(_) => return internal("lock poisoned".to_string()),
        };
        let mut games = match db.list_games() {
            Ok(games) => games,
            Err(error) => return internal(error.to_string()),
        };
        publish_best_nav(&games);
        games.retain(|game| withhold_page(game).is_none());
        let published = published_slugs(&games);
        let found = match db.get_outlet(&slug) {
            Ok(outlet) => outlet,
            Err(error) => return internal(error.to_string()),
        };
        (found, published)
    };
    let (found, published) = loaded;
    let Some(mut outlet) = found else {
        return (
            StatusCode::NOT_FOUND,
            document(
                Section::Other,
                "Not found",
                "<h1 class=\"page\">Outlet not found.</h1>",
                None,
                &Seo::default(),
            ),
        );
    };
    let sort = normalize_review_sort(query.sort.as_deref());
    sort_outlet_reviews(&mut outlet.reviews, sort, outlet.mu_global);
    ok(Section::Outlets, &outlet.name, &outlet_page(&outlet, sort, &published))
}

fn normalize_game_sort(sort: Option<&str>) -> &'static str {
    match sort {
        Some("mean") => "mean",
        Some("title") => "title",
        Some("reviews") => "reviews",
        Some("released") => "released",
        _ => "score",
    }
}

fn normalize_game_filters(query: &GameListQuery) -> GameFilters {
    let platform = query
        .platform
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("all")
        .to_string();
    let year = query
        .year
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("all")
        .to_string();
    let min_reviews = query.min_reviews.unwrap_or(DEFAULT_MIN_REVIEWS).max(0);
    GameFilters {
        platform,
        year,
        min_reviews,
    }
}

fn collect_platforms(games: &[GameView]) -> Vec<(String, String)> {
    let mut map: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    for game in games {
        for platform in &game.platforms {
            let key = platform_key(platform);
            map.entry(key.clone())
                .or_insert_with(|| platform_label(&key));
        }
    }
    map.into_iter().collect()
}

fn collect_years(games: &[GameView]) -> Vec<i32> {
    let mut years: Vec<i32> = games.iter().filter_map(|game| game.release_year).collect();
    years.sort_unstable();
    years.dedup();
    years.reverse();
    years
}

pub fn mentioned_platforms(text: &str) -> Vec<String> {
    crate::platforms::mentioned_platforms(text)
}

fn platform_key(raw: &str) -> String {
    crate::platforms::platform_key(raw)
}

fn platform_label(key: &str) -> String {
    crate::platforms::platform_label(key)
}

fn catalog_port_keys(game: &GameView) -> Vec<String> {
    let mut keys: Vec<String> = game
        .platforms
        .iter()
        .map(|platform| platform_key(platform))
        .filter(|key| !key.is_empty())
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

fn named_port_keys(review: &ReviewView) -> Vec<String> {
    let url = review.review_url.as_deref().unwrap_or("");
    let excerpt = review.excerpt.as_deref().unwrap_or("");
    let path = crate::platforms::path_platform_keys(url);
    let mut keys = if !path.is_empty() {
        path
    } else if !review.platforms.is_empty() {
        review
            .platforms
            .iter()
            .map(|platform| platform_key(platform))
            .filter(|key| !key.is_empty())
            .collect()
    } else {
        crate::platforms::attributed_platforms(url, excerpt)
    };
    keys.sort();
    keys.dedup();
    keys
}

/// A review stays on the catalog ports it names. A name that is not one of
/// those ports, or no name at all, counts in the overall score only.
fn review_port_keys(review: &ReviewView, catalog: &[String]) -> Vec<String> {
    let mut matched: Vec<String> = named_port_keys(review)
        .into_iter()
        .filter(|key| catalog.iter().any(|item| item == key))
        .collect();
    matched.sort();
    matched.dedup();
    matched
}

fn port_stat(
    tagged: &[(&ReviewView, Vec<String>)],
    mu_global: f64,
    port: Option<&str>,
) -> (Option<f64>, usize) {
    let mut sum = 0.0;
    let mut n = 0usize;
    for (review, keys) in tagged {
        if !counts_for_score(review) {
            continue;
        }
        if let Some(port) = port {
            if !keys.iter().any(|key| key == port) {
                continue;
            }
        }
        sum += crate::engine::map_z(review.z_score, mu_global);
        n += 1;
    }
    if n == 0 {
        (None, 0)
    } else {
        (Some(sum / n as f64), n)
    }
}

fn port_score_html(score: Option<f64>, _count: usize) -> String {
    let Some(score) = score else {
        return "<span class=\"score-pending\">No score yet</span>".to_string();
    };
    score_figure(score, "score score-compact", "")
}

fn port_chip_score(score: Option<f64>) -> String {
    match score {
        Some(value) => score_figure(value, "score score-compact score-meta-num", ""),
        None => "<span class=\"score-pending\">—</span>".to_string(),
    }
}

fn port_score_plain(score: Option<f64>, count: usize) -> String {
    match score {
        None => "No score yet".to_string(),
        Some(score) if count > 0 && count < 10 => {
            format!("{}, provisional score", fmt_score(score))
        }
        Some(score) => fmt_score(score),
    }
}

fn port_chip(key: &str, label: &str, score: Option<f64>, count: usize, pressed: bool) -> String {
    let plain = port_score_plain(score, count);
    format!(
        "<button type=\"button\" data-port=\"{key}\" data-count=\"{count}\" aria-pressed=\"{pressed}\" aria-label=\"{label}, score {plain}\">\
           <span class=\"port-name\">{label}</span>\
           <span class=\"port-score\">{score_html}</span>\
         </button>",
        key = esc(key),
        label = esc(label),
        plain = esc(&plain),
        count = count,
        score_html = port_chip_score(score),
        pressed = if pressed { "true" } else { "false" },
    )
}

fn port_release_date(game: &GameView, key: &str) -> Option<String> {
    game.platform_releases
        .iter()
        .find(|(platform, _)| platform == key)
        .map(|(_, date)| format_release_day(date))
}

fn port_approx_date(game: &GameView, key: &str) -> Option<String> {
    game.platform_release_approx
        .iter()
        .find(|(platform, _)| platform == key)
        .map(|(_, label)| label.clone())
        .or_else(|| {
            if game.released_on.as_deref().and_then(ordinal_date).is_none() {
                game.release_approx
                    .as_deref()
                    .map(str::trim)
                    .filter(|label| !label.is_empty())
                    .map(str::to_string)
            } else {
                None
            }
        })
}

#[allow(dead_code)]
fn ports_section(game: &GameView, tagged: &[(&ReviewView, Vec<String>)]) -> String {
    let ports = catalog_port_keys(game);
    if ports.is_empty() {
        return String::new();
    }
    let mut html = String::from("<section class=\"ports\"><h2>Platforms</h2>");
    for key in ports {
        let (score, count) = port_stat(tagged, game.mu_global, Some(&key));
        let label = platform_label(&key);
        let mut meta = count_label(count, "review", "reviews");
        if let Some(date) = port_release_date(game, &key) {
            meta.push_str(" · Released ");
            meta.push_str(&date);
        } else if let Some(label) = port_approx_date(game, &key) {
            meta.push_str(" · ");
            meta.push_str(&label);
        }
        let provisional = if score.is_some() {
            early_badge(count as i64, false).trim_start().to_string()
        } else {
            String::new()
        };
        html.push_str(&format!(
            "<article class=\"port-card\" data-port=\"{key}\">\
               <div class=\"port-copy\">\
                 <h3>{label}</h3>\
                 <p class=\"port-meta\">{meta}</p>\
                 {provisional}\
               </div>\
               <div class=\"port-score\">{score}</div>\
             </article>",
            key = esc(&key),
            label = esc(&label),
            meta = esc(&meta),
            provisional = provisional,
            score = port_score_html(score, count),
        ));
    }
    html.push_str("</section>");
    html
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = (year - era * 400) as u64;
    let month_prime = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * month_prime as u64 + 2) / 5 + day as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

fn ordinal_date(value: &str) -> Option<i64> {
    let mut parts = value.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: u32 = parts.next()?.parse().ok()?;
    let day: u32 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some(days_from_civil(year, month, day))
}

fn today_ordinal() -> i64 {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0);
    secs.div_euclid(86_400)
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = (if z >= 0 { z } else { z - 146096 }) / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let mut y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    if m <= 2 {
        y += 1;
    }
    (y, m as u32, d as u32)
}

const MONTH_SHORT: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Monday = 0 … Sunday = 6. Unix epoch day 0 was a Thursday.
fn weekday_monday0(ordinal: i64) -> i64 {
    (ordinal + 3).rem_euclid(7)
}

fn monday_on_or_before(ordinal: i64) -> i64 {
    ordinal - weekday_monday0(ordinal)
}

fn monday_of_iso_week(year: i32, week: u32) -> i64 {
    let jan4 = days_from_civil(year as i64, 1, 4);
    let week1_monday = jan4 - weekday_monday0(jan4);
    week1_monday + (week as i64 - 1) * 7
}

fn iso_year_week(ordinal: i64) -> (i32, u32) {
    let thursday = ordinal + (3 - weekday_monday0(ordinal));
    let (ty, _, _) = civil_from_days(thursday);
    let year = ty as i32;
    let week1_monday = monday_of_iso_week(year, 1);
    let week = ((thursday - week1_monday) / 7 + 1) as u32;
    (year, week)
}

fn iso_week_stamp(year: i32, week: u32) -> String {
    format!("{year}-w{week:02}")
}

fn format_week_range(monday: i64, sunday: i64) -> String {
    let (y0, m0, d0) = civil_from_days(monday);
    let (y1, m1, d1) = civil_from_days(sunday);
    let ms = MONTH_SHORT[(m0 as usize).saturating_sub(1)];
    let me = MONTH_SHORT[(m1 as usize).saturating_sub(1)];
    if y0 == y1 && m0 == m1 {
        format!("{ms} {d0}–{d1}, {y0}")
    } else if y0 == y1 {
        format!("{ms} {d0}–{me} {d1}, {y0}")
    } else {
        format!("{ms} {d0}, {y0}–{me} {d1}, {y1}")
    }
}

fn format_release_day(value: &str) -> String {
    let Some(ordinal) = ordinal_date(value) else {
        return value.to_string();
    };
    let (y, m, d) = civil_from_days(ordinal);
    let month = MONTH_SHORT[(m as usize).saturating_sub(1)];
    format!("{month} {d}, {y}")
}

fn review_byline(review: &ReviewView) -> String {
    let mut bits = Vec::new();
    if let Some(day) = review
        .reviewed_on
        .as_deref()
        .filter(|value| ordinal_date(value).is_some())
    {
        bits.push(format!(
            "<time datetime=\"{date}\">{day}</time>",
            date = esc(day),
            day = esc(&format_release_day(day)),
        ));
    }
    if let Some(author) = review
        .reviewer
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        bits.push(esc(author));
    }
    if bits.is_empty() {
        String::new()
    } else {
        format!(" · {}", bits.join(" · "))
    }
}

/// Released in the last 30 days. Games with no day-level date keep the 10-review rule.
fn is_recent_on(released_on: Option<&str>, today: i64) -> bool {
    let Some(released) = released_on.and_then(ordinal_date) else {
        return false;
    };
    let age = today - released;
    (0..=30).contains(&age)
}

fn is_recent(game: &GameView) -> bool {
    is_recent_on(game.released_on.as_deref(), today_ordinal())
}

fn is_upcoming_on(released_on: Option<&str>, today: i64) -> bool {
    released_on
        .and_then(ordinal_date)
        .is_some_and(|released| released > today)
}

/// Games with no verifiable scored reviews stay below the public floor.
pub(crate) fn under_review_floor(game: &GameView) -> bool {
    game.review_count < 1
}

fn passes_min_on(count: i64, released_on: Option<&str>, today: i64, min_reviews: i64) -> bool {
    if count >= min_reviews {
        return true;
    }
    // Choosing 10+ still keeps a release from the last 30 days once it has 1 review.
    min_reviews == RECENT_LISTING_MIN && is_recent_on(released_on, today) && count >= 1
}

fn passes_listing_min(game: &GameView, min_reviews: i64) -> bool {
    passes_min_on(
        game.review_count,
        game.released_on.as_deref(),
        today_ordinal(),
        min_reviews,
    )
}

/// Listing surfaces hide 0-review games; those pages stay published as noindex drafts.
pub(crate) fn withhold_page(game: &GameView) -> Option<String> {
    if !under_review_floor(game) {
        return None;
    }
    Some("0 critic reviews".to_string())
}

fn early_badge(count: i64, _recent: bool) -> String {
    if count > 0 && count < 10 {
        " <span class=\"provisional\">provisional score</span>".to_string()
    } else {
        String::new()
    }
}

fn game_matches(game: &GameView, filters: &GameFilters) -> bool {
    if !passes_listing_min(game, filters.min_reviews) {
        return false;
    }
    if filters.year != "all" {
        let Ok(year) = filters.year.parse::<i32>() else {
            return false;
        };
        if game.release_year != Some(year) {
            return false;
        }
    }
    if filters.platform != "all" {
        let wanted = platform_key(&filters.platform);
        if !game
            .platforms
            .iter()
            .any(|platform| platform_key(platform) == wanted)
        {
            return false;
        }
    }
    true
}

#[allow(dead_code)]
fn game_list_query(sort: &str, filters: &GameFilters) -> String {
    let mut parts: Vec<String> = Vec::new();
    if sort != "score" {
        parts.push(format!("sort={}", esc(sort)));
    }
    if filters.platform != "all" {
        parts.push(format!("platform={}", esc(&filters.platform)));
    }
    if filters.year != "all" {
        parts.push(format!("year={}", esc(&filters.year)));
    }
    if filters.min_reviews != 0 {
        parts.push(format!("min_reviews={}", filters.min_reviews));
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!("?{}", parts.join("&"))
    }
}

fn normalize_outlet_sort(sort: Option<&str>) -> &'static str {
    match sort {
        Some("name") => "name",
        Some("mu") => "mu",
        Some("mu_prime") => "mu_prime",
        _ => "reviews",
    }
}

fn normalize_review_sort(sort: Option<&str>) -> &'static str {
    match sort {
        Some("score") => "score",
        Some("z") => "z",
        Some("newest") => "newest",
        _ => "name",
    }
}

fn sort_games(games: &mut [GameView], sort: &str) {
    match sort {
        "mean" => games.sort_by(|a, b| {
            b.simple_mean
                .partial_cmp(&a.simple_mean)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.title.cmp(&b.title))
        }),
        "title" => games.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase())),
        "reviews" => games.sort_by(|a, b| {
            b.review_count
                .cmp(&a.review_count)
                .then_with(|| a.title.cmp(&b.title))
        }),
        "released" => games.sort_by(|a, b| {
            let a_day = a.released_on.as_deref().and_then(ordinal_date);
            let b_day = b.released_on.as_deref().and_then(ordinal_date);
            match (a_day, b_day) {
                (Some(left), Some(right)) => right.cmp(&left).then_with(|| a.title.cmp(&b.title)),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => a.title.cmp(&b.title),
            }
        }),
        _ => games.sort_by(|a, b| {
            b.agg_score
                .partial_cmp(&a.agg_score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.title.cmp(&b.title))
        }),
    }
}

fn sort_outlets(outlets: &mut [OutletView], sort: &str) {
    match sort {
        "name" => outlets.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
        "mu" => outlets.sort_by(|a, b| {
            b.mu
                .partial_cmp(&a.mu)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.name.cmp(&b.name))
        }),
        "mu_prime" => outlets.sort_by(|a, b| {
            b.mu_prime
                .partial_cmp(&a.mu_prime)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.name.cmp(&b.name))
        }),
        _ => outlets.sort_by(|a, b| b.n.cmp(&a.n).then_with(|| a.name.cmp(&b.name))),
    }
}

fn sort_game_reviews(reviews: &mut [ReviewView], sort: &str, mu_global: f64) {
    match sort {
        "score" => reviews.sort_by(|a, b| {
            let a_mapped = crate::engine::map_z(a.z_score, mu_global);
            let b_mapped = crate::engine::map_z(b.z_score, mu_global);
            b_mapped
                .partial_cmp(&a_mapped)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.outlet_name.cmp(&b.outlet_name))
        }),
        "z" => reviews.sort_by(|a, b| {
            b.z_score
                .partial_cmp(&a.z_score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.outlet_name.cmp(&b.outlet_name))
        }),
        "newest" => reviews.sort_by(|a, b| {
            let a_day = a.reviewed_on.as_deref().and_then(ordinal_date);
            let b_day = b.reviewed_on.as_deref().and_then(ordinal_date);
            match (a_day, b_day) {
                (Some(left), Some(right)) => right
                    .cmp(&left)
                    .then_with(|| a.outlet_name.cmp(&b.outlet_name)),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => a.outlet_name.cmp(&b.outlet_name),
            }
        }),
        _ => reviews.sort_by(|a, b| {
            a.outlet_name
                .to_lowercase()
                .cmp(&b.outlet_name.to_lowercase())
        }),
    }
}

fn sort_outlet_reviews(
    reviews: &mut [crate::db::OutletReviewView],
    sort: &str,
    mu_global: f64,
) {
    match sort {
        "score" => reviews.sort_by(|a, b| {
            let a_mapped = crate::engine::map_z(a.z_score, mu_global);
            let b_mapped = crate::engine::map_z(b.z_score, mu_global);
            b_mapped
                .partial_cmp(&a_mapped)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.game_title.cmp(&b.game_title))
        }),
        "z" => reviews.sort_by(|a, b| {
            b.z_score
                .partial_cmp(&a.z_score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.game_title.cmp(&b.game_title))
        }),
        _ => reviews.sort_by(|a, b| {
            a.game_title
                .to_lowercase()
                .cmp(&b.game_title.to_lowercase())
        }),
    }
}

fn sort_bar(_base: &str, current: &str, _default: &str, options: &[(&str, &str)]) -> String {
    let mut html = String::from(
        "<nav class=\"sort\" aria-label=\"Sort by\"><span class=\"label\">Sort by</span>",
    );
    for (key, label) in options {
        let current_attr = if current == *key {
            " aria-current=\"true\""
        } else {
            ""
        };
        let dir_attr = if current == *key {
            format!(" data-dir=\"{}\"", default_sort_dir(key))
        } else {
            String::new()
        };
        html.push_str(&format!(
            "<button type=\"button\" data-sort=\"{key}\"{current_attr}{dir_attr}>{label}</button>",
            key = esc(key),
            current_attr = current_attr,
            dir_attr = dir_attr,
            label = esc(label),
        ));
    }
    html.push_str("</nav>");
    html
}

fn default_sort_dir(key: &str) -> &'static str {
    match key {
        "title" | "name" => "asc",
        _ => "desc",
    }
}

fn page_href(page: usize) -> String {
    if page <= 1 {
        "/".to_string()
    } else {
        format!("/page/{page}/")
    }
}

fn pager_head(page: usize, page_count: usize) -> String {
    let mut html = String::new();
    if page > 1 {
        html.push_str(&format!(
            "<link rel=\"prev\" href=\"{SITE_URL}{href}\">",
            href = page_href(page - 1)
        ));
    }
    if page < page_count {
        html.push_str(&format!(
            "<link rel=\"next\" href=\"{SITE_URL}{href}\">",
            href = page_href(page + 1)
        ));
    }
    html
}

fn pager_nav(page: usize, page_count: usize) -> String {
    if page_count <= 1 {
        return String::new();
    }
    let prev = if page > 1 {
        format!("<a href=\"{}\" rel=\"prev\">Previous</a>", page_href(page - 1))
    } else {
        String::new()
    };
    let next = if page < page_count {
        format!("<a href=\"{}\" rel=\"next\">Next</a>", page_href(page + 1))
    } else {
        String::new()
    };
    format!(
        "<nav class=\"pager\" id=\"pager\" aria-label=\"Pages\">{prev}<span>Page {page} of {page_count}</span>{next}</nav>"
    )
}

fn aria_current(active: bool) -> &'static str {
    if active {
        " aria-current=\"page\""
    } else {
        ""
    }
}

#[derive(Clone)]
struct BestNavItem {
    key: String,
    label: String,
    years: Vec<i32>,
}

static BEST_NAV: std::sync::Mutex<Vec<BestNavItem>> = std::sync::Mutex::new(Vec::new());

fn best_nav_items(games: &[GameView]) -> Vec<BestNavItem> {
    let catalog = best_catalog(games);
    let mut items = Vec::new();
    for key in best_platform_keys() {
        if !catalog.hubs.contains(*key) {
            continue;
        }
        let mut years: Vec<i32> = catalog
            .years
            .iter()
            .filter(|(platform, _)| platform == key)
            .map(|(_, year)| *year)
            .collect();
        years.sort_unstable_by(|a, b| b.cmp(a));
        if years.is_empty() {
            continue;
        }
        items.push(BestNavItem {
            key: (*key).to_string(),
            label: platform_label(key),
            years,
        });
    }
    items
}

fn publish_best_nav(games: &[GameView]) {
    let items = best_nav_items(games);
    match BEST_NAV.lock() {
        Ok(mut slot) => *slot = items,
        Err(poisoned) => *poisoned.into_inner() = items,
    }
}

fn best_menu_markup(items: &[BestNavItem], path: &str) -> String {
    let on_best = path == "/best" || path.starts_with("/best/");
    if items.is_empty() {
        return format!(
            "<a href=\"/best/\"{best}>Best of</a>",
            best = aria_current(on_best)
        );
    }
    let mut html = format!(
        "<div class=\"nav-drop\"><a class=\"nav-drop-toggle\" href=\"/best/\" aria-haspopup=\"true\"{best}>Best of</a><div class=\"nav-menu\">",
        best = aria_current(on_best)
    );
    for item in items {
        let platform_path = format!("/best/{}/", item.key);
        let on_platform = path.trim_end_matches('/') == platform_path.trim_end_matches('/');
        html.push_str("<div class=\"nav-best\">");
        html.push_str(&format!(
            "<a class=\"nav-platform\" href=\"{platform_path}\"{current}>{label}</a>",
            current = aria_current(on_platform),
            label = esc(&item.label),
        ));
        if !item.years.is_empty() {
            html.push_str("<span class=\"nav-years\">");
            for year in &item.years {
                let year_path = format!("/best/{key}/{year}/", key = item.key);
                let on_year = path.trim_end_matches('/') == year_path.trim_end_matches('/');
                html.push_str(&format!(
                    "<a href=\"{year_path}\"{current}>{year}</a>",
                    current = aria_current(on_year),
                ));
            }
            html.push_str("</span>");
        }
        html.push_str("</div>");
    }
    html.push_str("</div></div>");
    html
}

const BRAND_LOCKUP_FULL: &str =
    include_str!("../../assets/brand/sourcecritic-logo/sourcecritic-logo-dark.svg");
const BRAND_LOCKUP_COMPACT: &str =
    include_str!("../../assets/brand/sourcecritic-logo/sourcecritic-logo-compact-dark.svg");
const BRAND_FAN: &str = include_str!("../../assets/brand/sourcecritic-logo/brass-fan.svg");

fn brand_svg_markup(raw: &str) -> String {
    // Inline SVG already has aria-label; strip XML decl / newlines for the header.
    raw.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with("<?xml"))
        .collect::<Vec<_>>()
        .join("")
}

fn site_header(section: Section, path: Option<&str>) -> String {
    let path = path.unwrap_or("");
    let on_ranking = path.starts_with("/outlets/ranking");
    let items = match BEST_NAV.lock() {
        Ok(slot) => slot.clone(),
        Err(poisoned) => poisoned.into_inner().clone(),
    };
    let best = best_menu_markup(&items, path);
    let lockup_full = brand_svg_markup(BRAND_LOCKUP_FULL);
    let lockup_compact = brand_svg_markup(BRAND_LOCKUP_COMPACT);
    format!(
        "<header>\
           <div class=\"band-inner\">\
             <div class=\"header-bar\">\
               <a class=\"brand\" href=\"/\">\
                 <span class=\"brand-full\">{lockup_full}</span>\
                 <span class=\"brand-compact\">{lockup_compact}</span>\
               </a>\
               <button type=\"button\" class=\"nav-toggle\" aria-expanded=\"false\" aria-controls=\"site-nav\" aria-label=\"Menu\">\
                 <span class=\"nav-toggle-bars\" aria-hidden=\"true\"></span>\
               </button>\
             </div>\
             <nav class=\"site-nav\" id=\"site-nav\" aria-label=\"Site\">\
               <div class=\"nav-group\">\
                 <a href=\"/\"{games}>Games</a>\
                 <a href=\"/releases/\"{releases}>Releases</a>\
                 <a href=\"/outlets/\"{outlets}>Outlets</a>\
                 <a href=\"/score/\"{score}>The score</a>\
                 <a href=\"/about/\"{about}>About</a>\
               </div>\
               <div class=\"nav-group\">\
                 {best}\
                 <a href=\"/most-divisive/\"{divisive}>Most divisive</a>\
                 <a href=\"/disagreements/\"{disagreements}>Disagreements</a>\
                 <a href=\"/outlets/ranking/\"{habits}>Outlet habits</a>\
                 <a href=\"/account/\"{account}>Account</a>\
               </div>\
             </nav>\
           </div>\
         </header>",
        lockup_full = lockup_full,
        lockup_compact = lockup_compact,
        games = aria_current(matches!(section, Section::Games)),
        releases = aria_current(path.starts_with("/releases")),
        outlets = aria_current(matches!(section, Section::Outlets) && !on_ranking),
        score = aria_current(matches!(section, Section::Score)),
        about = aria_current(matches!(section, Section::About)),
        divisive = aria_current(path.starts_with("/most-divisive")),
        disagreements = aria_current(path.starts_with("/disagreements")),
        habits = aria_current(on_ranking),
        account = aria_current(path.starts_with("/account")),
    )
}

fn site_footer() -> String {
    let lockup_compact = brand_svg_markup(BRAND_LOCKUP_COMPACT);
    let fan = brand_svg_markup(BRAND_FAN);
    format!(
        "<footer class=\"site-footer\">\
           <div class=\"band-inner footer-inner\">\
             <div class=\"footer-brand\">\
               <a class=\"brand\" href=\"/\" aria-label=\"SourceCritic home\">{lockup_compact}</a>\
               <p>Game metadata and cover art come from IGDB, powered by Twitch. Reviews remain the property of each publication: SourceCritic shows the score, a short excerpt, and a link.</p>\
             </div>\
             <nav aria-label=\"Footer\">\
               <a href=\"/privacy/\">Privacy</a>\
               <a href=\"/terms/\">Terms</a>\
               <a href=\"/about/\">About</a>\
               <a href=\"#cookie-banner\" id=\"cookie-settings\">Cookie settings</a>\
             </nav>\
             <div class=\"footer-end\">\
               <span class=\"footer-fan\">{fan}</span>\
               <p class=\"footer-copy\">© 2026 SourceCritic</p>\
             </div>\
           </div>\
         </footer>",
        lockup_compact = lockup_compact,
        fan = fan,
    )
}

fn cookie_banner() -> String {
    String::from(
        "<div class=\"cookie-banner\" id=\"cookie-banner\" role=\"dialog\" aria-label=\"Cookie consent\">\
           <p>We use cookies for anonymous analytics and ads.</p>\
           <div class=\"cookie-actions\">\
             <button type=\"button\" class=\"accept\" id=\"cookie-accept\">Accept</button>\
             <button type=\"button\" class=\"reject\" id=\"cookie-reject\">Reject</button>\
             <a href=\"/about/\">Privacy</a>\
           </div>\
         </div>",
    )
}

fn site_config() -> serde_json::Value {
    serde_json::from_str(include_str!("../../data/config.json")).unwrap_or_else(|_| serde_json::json!({}))
}

fn gtm_container_id() -> Option<String> {
    let id = configured_id("gtm_id")?;
    let valid = id.starts_with("GTM-")
        && id.len() > 4
        && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    if valid {
        Some(id)
    } else {
        None
    }
}

fn configured_id(key: &str) -> Option<String> {
    let value = site_config()
        .get(key)
        .and_then(|item| item.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if value.is_empty() {
        return None;
    }
    if value.contains("YOUR_") {
        warn_placeholder(key);
        return None;
    }
    Some(value)
}

fn warn_placeholder(key: &str) {
    use std::sync::Mutex;
    static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let mut seen = SEEN.lock().unwrap_or_else(|err| err.into_inner());
    if seen.iter().any(|item| item == key) {
        return;
    }
    eprintln!("warning: {key} is still a placeholder, so that integration is hidden");
    seen.push(key.to_string());
}

fn newsletter_form() -> String {
    let Some(username) = configured_id("buttondown_username") else {
        return String::new();
    };
    let endpoint = format!(
        "https://buttondown.com/api/emails/embed-subscribe/{username}"
    );
    format!(
        "<h3>This week's releases and scores</h3>\
         <p class=\"muted\">The form opens the newsletter provider. SourceCritic does not store the address.</p>\
         <form class=\"newsletter\" action=\"{endpoint}\" method=\"post\" target=\"_blank\">\
           <label>Email <input type=\"email\" name=\"email\" required autocomplete=\"email\" placeholder=\"you@example.com\"></label>\
           <button type=\"submit\">Subscribe</button>\
         </form>",
        endpoint = esc(&endpoint),
    )
}

fn item_list_json(name: &str, games: &[GameView]) -> String {
    let items: Vec<String> = games
        .iter()
        .enumerate()
        .map(|(index, game)| {
            format!(
                "{{\"@type\":\"ListItem\",\"position\":{},\"name\":{},\"url\":\"{SITE_URL}/game/{}/\"}}",
                index + 1,
                serde_json::to_string(&game.title).unwrap_or_else(|_| "\"\"".into()),
                public_slug(&game.slug, &game.title),
            )
        })
        .collect();
    format!(
        "{{\"@context\":\"https://schema.org\",\"@type\":\"ItemList\",\"name\":{},\"itemListElement\":[{}]}}",
        serde_json::to_string(name).unwrap_or_else(|_| "\"\"".into()),
        items.join(",")
    )
}

const WEEKDAY_SHORT: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

fn week_carousel(all_games: &[GameView]) -> String {
    let today = today_ordinal();
    let (year, week) = iso_year_week(today);
    let monday = monday_of_iso_week(year, week);
    let sunday = monday + 6;
    let range = format_week_range(monday, sunday);
    let has_dated_release = all_games.iter().any(|game| {
        release_date(game).is_some_and(|day| (monday..=sunday).contains(&day))
            && release_calendar_game(game)
    });
    if !has_dated_release {
        let (_, coming) = release_week_sections(all_games, monday, sunday);
        let mut rows = String::new();
        for game in coming.iter().take(3) {
            rows.push_str(&release_out_row(game));
        }
        return format!(
            "<section class=\"week-carousel\" id=\"week-carousel\" aria-label=\"This week&apos;s releases\">\
               <div class=\"week-carousel-head\">\
                 <h2>This week</h2>\
                 <a href=\"/releases/\">{range}</a>\
               </div>\
               <p class=\"week-carousel-empty\">No dated releases this week. See the <a href=\"/releases/\">release calendar</a>.</p>\
               {rows}\
             </section>",
            range = esc(&range),
            rows = rows,
        );
    }
    let active = weekday_monday0(today) as usize;
    let mut tabs = String::new();
    let mut slides = String::new();
    for offset in 0..7i64 {
        let day = monday + offset;
        let (_, _, dom) = civil_from_days(day);
        let label = WEEKDAY_SHORT[offset as usize];
        let selected = if offset as usize == active {
            "true"
        } else {
            "false"
        };
        tabs.push_str(&format!(
            "<button type=\"button\" role=\"tab\" id=\"week-tab-{offset}\" aria-controls=\"week-slide-{offset}\" \
               data-week-day=\"{offset}\" aria-selected=\"{selected}\" tabindex=\"{tab}\">{label}<small>{dom}</small></button>",
            tab = if offset as usize == active { "0" } else { "-1" },
        ));
        let mut day_games: Vec<&GameView> = all_games
            .iter()
            .filter(|game| {
                game.released_on
                    .as_deref()
                    .and_then(ordinal_date)
                    .is_some_and(|released| released == day)
                    && release_calendar_game(game)
            })
            .collect();
        // Home carousel: top 3 of the curated day by IGDB hype, then title.
        day_games.sort_by(|a, b| {
            b.hypes
                .cmp(&a.hypes)
                .then_with(|| a.title.cmp(&b.title))
        });
        day_games.truncate(3);
        let hidden = if offset as usize == active {
            ""
        } else {
            " hidden"
        };
        slides.push_str(&format!(
            "<div class=\"week-slide\" id=\"week-slide-{offset}\" role=\"tabpanel\" aria-labelledby=\"week-tab-{offset}\" \
               data-week-slide=\"{offset}\"{hidden}>"
        ));
        if day_games.is_empty() {
            slides.push_str("<p class=\"week-slide-empty\">No releases dated this day.</p>");
        } else {
            for game in day_games {
                slides.push_str(&release_out_row(game));
            }
        }
        slides.push_str("</div>");
    }
    format!(
        "<section class=\"week-carousel\" id=\"week-carousel\" aria-label=\"This week&apos;s releases\" data-active-day=\"{active}\">\
           <div class=\"week-carousel-head\">\
             <h2>This week</h2>\
             <a href=\"/releases/\">{range}</a>\
             <div class=\"week-carousel-controls\">\
               <button type=\"button\" data-week-prev aria-label=\"Previous day\">←</button>\
               <button type=\"button\" data-week-next aria-label=\"Next day\">→</button>\
             </div>\
           </div>\
           <div class=\"week-days\" role=\"tablist\" aria-label=\"Days of the week\">{tabs}</div>\
           {slides}\
         </section>",
        active = active,
        range = esc(&range),
        tabs = tabs,
        slides = slides,
    )
}

const RECENTLY_RELEASED_CAP: usize = 8;
const RECENTLY_REVIEWED_CAP: usize = 10;
const RECENTLY_REVIEWED_PER_GAME: usize = 2;

fn recently_released_games<'a>(all_games: &'a [GameView], today: i64) -> Vec<&'a GameView> {
    let mut games: Vec<&GameView> = all_games
        .iter()
        .filter(|game| {
            release_date(game).is_some_and(|day| (0..=30).contains(&(today - day)))
                && game.review_count >= 1
                && !under_review_floor(game)
                && withhold_page(game).is_none()
                && release_calendar_game(game)
                && !release_title_is_junk(&game.title)
        })
        .collect();
    games.sort_by(|a, b| {
        let a_day = release_date(a).unwrap_or(0);
        let b_day = release_date(b).unwrap_or(0);
        b_day
            .cmp(&a_day)
            .then_with(|| b.hypes.cmp(&a.hypes))
            .then_with(|| a.title.cmp(&b.title))
    });
    games.truncate(RECENTLY_RELEASED_CAP);
    games
}

fn recently_released_section(all_games: &[GameView]) -> String {
    let games = recently_released_games(all_games, today_ordinal());
    if games.is_empty() {
        return String::new();
    }
    let mut rows = String::new();
    for game in games {
        rows.push_str(&release_out_row(game));
    }
    format!(
        "<section class=\"recently-released\" id=\"recently-released\" aria-label=\"Recently released\">\
           <h2>Recently released</h2>\
           {rows}\
         </section>"
    )
}

fn recently_reviewed_section(reviews: &[RecentReviewView]) -> String {
    let rows: Vec<&RecentReviewView> = reviews
        .iter()
        .filter(|review| ordinal_date(&review.reviewed_on).is_some())
        .take(RECENTLY_REVIEWED_CAP)
        .collect();
    if rows.is_empty() {
        return String::new();
    }
    let mut html = String::from(
        "<section class=\"recently-reviewed\" id=\"recently-reviewed\" aria-label=\"Recently reviewed\">\
           <h2>Recently reviewed</h2>",
    );
    for review in rows {
        let game_slug = public_slug(&review.game_slug, &review.game_title);
        let raw = presented_raw(
            &review.outlet_slug,
            review.raw_score,
            review.scale_max,
            review.raw_score_norm,
        );
        html.push_str(&format!(
            "<article class=\"recent-review\">\
               <span><strong><a href=\"/game/{game_slug}/\">{title}</a></strong>\
                 <small><a href=\"/outlet/{outlet_slug}/\">{outlet}</a> · \
                   <time datetime=\"{date}\">{day}</time> · {raw}</small></span>\
               {score}\
             </article>",
            game_slug = esc(&game_slug),
            title = esc(&review.game_title),
            outlet_slug = esc(&review.outlet_slug),
            outlet = esc(&review.outlet_name),
            date = esc(&review.reviewed_on),
            day = esc(&format_release_day(&review.reviewed_on)),
            raw = esc(&raw),
            score = score_figure(review.raw_score_norm, "score score-compact", ""),
        ));
    }
    html.push_str("</section>");
    html
}

const RSS_FEED_CAP: usize = 50;

struct RssItem {
    date: String,
    title: String,
    link: String,
    guid: String,
}

fn xml_esc(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn rss_weekday(ordinal: i64) -> &'static str {
    match weekday_monday0(ordinal) {
        0 => "Mon",
        1 => "Tue",
        2 => "Wed",
        3 => "Thu",
        4 => "Fri",
        5 => "Sat",
        _ => "Sun",
    }
}

fn rss_pub_date(day: &str) -> Option<String> {
    let ordinal = ordinal_date(day)?;
    let (year, month, date) = civil_from_days(ordinal);
    let month_name = MONTH_SHORT[(month as usize).saturating_sub(1)];
    Some(format!(
        "{}, {date:02} {month_name} {year} 00:00:00 GMT",
        rss_weekday(ordinal)
    ))
}

fn rss_feed_xml(games: &[GameView], reviews: &[RecentReviewView], today: i64) -> String {
    let mut items = Vec::new();
    for game in games {
        let Some(day) = game.released_on.as_deref() else {
            continue;
        };
        let Some(released) = ordinal_date(day) else {
            continue;
        };
        if released > today || game.review_count < 1 || withhold_page(game).is_some() {
            continue;
        }
        let slug = public_slug(&game.slug, &game.title);
        let link = format!("{SITE_URL}/game/{slug}/");
        items.push(RssItem {
            date: day.to_string(),
            title: format!("Released: {} ({})", game.title, format_release_day(day)),
            guid: link.clone(),
            link,
        });
    }
    for review in reviews {
        if ordinal_date(&review.reviewed_on).is_none() {
            continue;
        }
        let slug = public_slug(&review.game_slug, &review.game_title);
        let link = format!("{SITE_URL}/game/{slug}/");
        let raw = presented_raw(
            &review.outlet_slug,
            review.raw_score,
            review.scale_max,
            review.raw_score_norm,
        );
        let guid = review
            .review_url
            .as_deref()
            .map(str::trim)
            .filter(|url| !url.is_empty())
            .unwrap_or(&link)
            .to_string();
        items.push(RssItem {
            date: review.reviewed_on.clone(),
            title: format!(
                "{} reviewed {}: {raw}",
                review.outlet_name, review.game_title
            ),
            link,
            guid,
        });
    }
    items.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| a.title.cmp(&b.title)));
    items.truncate(RSS_FEED_CAP);
    let last_build = items
        .first()
        .and_then(|item| rss_pub_date(&item.date))
        .or_else(|| {
            let (year, month, date) = civil_from_days(today);
            rss_pub_date(&format!("{year:04}-{month:02}-{date:02}"))
        })
        .unwrap_or_default();
    let mut body = String::new();
    for item in &items {
        let Some(pub_date) = rss_pub_date(&item.date) else {
            continue;
        };
        body.push_str(&format!(
            "    <item>\n\
               <title>{}</title>\n\
               <link>{}</link>\n\
               <guid isPermaLink=\"{}\">{}</guid>\n\
               <pubDate>{}</pubDate>\n\
             </item>\n",
            xml_esc(&item.title),
            xml_esc(&item.link),
            if item.guid == item.link { "true" } else { "false" },
            xml_esc(&item.guid),
            xml_esc(&pub_date),
        ));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <rss version=\"2.0\">\n\
           <channel>\n\
             <title>SourceCritic</title>\n\
             <link>{SITE_URL}/</link>\n\
             <description>New releases and recent critic reviews from SourceCritic.</description>\n\
             <lastBuildDate>{}</lastBuildDate>\n\
         {body}  </channel>\n\
         </rss>\n",
        xml_esc(&last_build),
    )
}

pub fn build_rss_feed(db: &crate::db::Database) -> Result<String, String> {
    let games = db.list_games().map_err(|error| error.to_string())?;
    let reviews = db
        .feed_dated_reviews(500)
        .map_err(|error| error.to_string())?;
    Ok(rss_feed_xml(&games, &reviews, today_ordinal()))
}

fn game_list(
    games: &[GameView],
    sort: &str,
    filters: &GameFilters,
    platforms: &[(String, String)],
    years: &[i32],
    catalog_total: usize,
    filtered_total: usize,
    page: usize,
    page_count: usize,
    week_games: Option<&[GameView]>,
    recent_reviews: Option<&[RecentReviewView]>,
) -> String {
    let mut html = String::from(
        "<h1 class=\"page\">Games</h1>\
         <p class=\"lead\">Outlet scores, adjusted so generous critics do not inflate a game and harsh critics do not drag it down.</p>",
    );
    if page <= 1 {
        if let Some(week) = week_games {
            html.push_str(&week_carousel(week));
            html.push_str(&recently_released_section(week));
        }
        if let Some(reviews) = recent_reviews {
            html.push_str(&recently_reviewed_section(reviews));
        }
    }
    html.push_str(&ad_unit("ad-home-end rect", "280px"));
    html.push_str(&browse_controls(filters, platforms, years, sort));
    let start = if filtered_total == 0 {
        0
    } else {
        (page - 1) * PAGE_SIZE + 1
    };
    let end = start.saturating_add(games.len().saturating_sub(if start == 0 { 0 } else { 1 }));
    html.push_str(&format!(
        "<p class=\"filter-meta\" id=\"filter-meta\">Showing {start}–{end} of {filtered_total} games.</p>",
    ));
    if catalog_total == 0 {
        html.push_str("<p class=\"empty\">No games yet.</p>");
        return html;
    }
    let rank_start = if filtered_total == 0 {
        1
    } else {
        (page - 1) * PAGE_SIZE + 1
    };
    let open = format!(
        "<p class=\"empty\" id=\"game-empty\" hidden>No games match these filters.</p>\
         <div id=\"game-list\" data-total=\"{filtered_total}\" data-rank-start=\"{rank_start}\">"
    );
    html.push_str(&open);
    for (index, game) in games.iter().enumerate() {
        let rank = rank_start + index;
        let top_class = if rank <= 3 { " row-top" } else { "" };
        let count = count_label(game.review_count as usize, "review", "reviews");
        let cover = cover_img(game.cover_path.as_deref(), false, &game.title);
        let score_value = adjusted_score(game);
        let mean_value = game.simple_mean.filter(|value| value.is_finite());
        let score_label = score_value.map(fmt_score).unwrap_or_else(|| "No score yet".into());
        let mean_label = mean_value.map(fmt_score).unwrap_or_else(|| "—".into());
        let score_sort = score_value.unwrap_or(f64::NEG_INFINITY);
        let mean_sort = mean_value.unwrap_or(f64::NEG_INFINITY);
        // Decision: sort by score highlights the SourceCritic score and puts the
        // simple mean in the subtitle. Sort by simple mean does the opposite.
        // The simple mean stays burgundy at regular weight.
        let platform_keys: Vec<String> = game
            .platforms
            .iter()
            .map(|platform| platform_key(platform))
            .collect();
        let platform_labels = platform_keys
            .iter()
            .map(|key| platform_label(key))
            .collect::<Vec<_>>()
            .join(", ");
        let year_attr = game
            .release_year
            .map(|year| year.to_string())
            .unwrap_or_default();
        let released_attr = game
            .released_on
            .as_deref()
            .filter(|value| ordinal_date(value).is_some())
            .unwrap_or("");
        let mut bits_prefix = String::new();
        if let Some(year) = game.release_year {
            bits_prefix.push_str(&year.to_string());
        }
        if !platform_labels.is_empty() {
            if !bits_prefix.is_empty() {
                bits_prefix.push_str(" · ");
            }
            bits_prefix.push_str(&platform_labels);
        }
        let bits_tail = if bits_prefix.is_empty() {
            String::new()
        } else {
            format!(" · {}", esc(&bits_prefix))
        };
        let meta_html = match (sort == "mean", score_value, mean_value) {
            (true, Some(score), Some(mean)) => {
                format!("score {}", colored_figure(score, score, mean))
            }
            (false, Some(_score), Some(mean)) => {
                format!(
                    "simple mean {}",
                    score_figure(mean, "score-compact score-meta-num", "")
                )
            }
            (true, Some(score), None) => format!("score {}", score_figure(score, "score-compact score-meta-num", "")),
            (false, None, Some(mean)) => {
                format!("simple mean {}", score_figure(mean, "score-compact score-meta-num", ""))
            }
            _ => String::new(),
        };
        let provisional = early_badge(game.review_count, is_recent(game));
        let provisional = provisional.trim_start().to_string();
        let secondary = if bits_tail.is_empty() {
            String::new()
        } else {
            format!("<span class=\"row-secondary\">{bits_tail}</span>")
        };
        let score_html = match score_value {
            Some(value) => score_figure(
                value,
                "score score-compact",
                if sort == "mean" {
                    "data-score-display hidden"
                } else {
                    "data-score-display"
                },
            ),
            None => {
                let hidden = if sort == "mean" { " hidden" } else { "" };
                format!("<span class=\"score score-compact\" data-score-display{hidden}>No score yet</span>")
            }
        };
        let mean_html = match mean_value {
            Some(value) => score_figure(
                value,
                "score score-compact",
                if sort == "mean" {
                    "data-mean-display"
                } else {
                    "data-mean-display hidden"
                },
            ),
            None => {
                let hidden = if sort == "mean" { "" } else { " hidden" };
                format!("<span class=\"score score-compact\" data-mean-display{hidden}>—</span>")
            }
        };
        html.push_str(&format!(
            "<a class=\"row{top_class}\" href=\"/game/{slug}/\" \
                data-score=\"{score_n}\" data-mean=\"{mean_n}\" data-reviews=\"{reviews}\" \
                data-title=\"{title_attr}\" data-year=\"{year}\" data-platforms=\"{plats}\" data-released=\"{released}\" \
                data-score-label=\"{score_label}\" data-mean-label=\"{mean_label}\">\
               <span class=\"meta\"><span class=\"row-rank\" data-rank=\"{rank}\" aria-hidden=\"true\">{rank}</span>{cover}<span class=\"title-block\"><strong>{title}</strong>\
                 <small><span class=\"row-secondary\" data-score-meta>{meta_html}</span><span class=\"row-dot row-secondary\"> · </span><span class=\"row-count\">{count}</span>{secondary}</small>{provisional}</span></span>\
               {score_html}{mean_html}\
             </a>",
            top_class = top_class,
            slug = esc(&public_slug(&game.slug, &game.title)),
            secondary = secondary,
            title = esc(&game.title),
            title_attr = esc(&game.title),
            count = esc(&count),
            meta_html = meta_html,
            provisional = provisional,
            score_html = score_html,
            mean_html = mean_html,
            score_n = score_sort,
            mean_n = mean_sort,
            reviews = game.review_count,
            year = esc(&year_attr),
            plats = esc(&platform_keys.join(" ")),
            released = esc(released_attr),
            score_label = esc(&score_label),
            mean_label = esc(&mean_label),
            cover = cover,
            rank = rank,
        ));
        if (index + 1) % 25 == 0 {
            html.push_str(&ad_unit("ad-inlist rect", "280px"));
        }
    }
    html.push_str("</div>");
    html.push_str(&pager_nav(page, page_count));
    html
}

fn filter_bar(
    filters: &GameFilters,
    platforms: &[(String, String)],
    years: &[i32],
    sort: &str,
) -> String {
    let mut html = format!(
        "<form class=\"filters\" id=\"game-filters\" data-sort=\"{sort}\" data-dir=\"{dir}\" aria-label=\"Filters\" role=\"search\">",
        sort = esc(sort),
        dir = default_sort_dir(sort),
    );

    html.push_str(
        "<label class=\"filter-search\">Search\
           <input type=\"search\" name=\"q\" placeholder=\"Search games\" autocomplete=\"off\" spellcheck=\"false\">\
         </label>",
    );

    html.push_str("<label>Platform<select name=\"platform\">");
    html.push_str(&option_html("all", "All platforms", filters.platform == "all"));
    for (key, label) in platforms {
        html.push_str(&option_html(key, label, filters.platform == *key));
    }
    html.push_str("</select></label>");

    html.push_str("<label>Year<select name=\"year\">");
    html.push_str(&option_html("all", "All years", filters.year == "all"));
    for year in years {
        let value = year.to_string();
        html.push_str(&option_html(
            &value,
            &value,
            filters.year == value,
        ));
    }
    html.push_str("</select></label>");

    html.push_str("<label>Min reviews<select name=\"min_reviews\">");
    for (value, label) in [
        (0, "Any"),
        (10, "10+"),
        (30, "30+"),
        (50, "50+"),
        (100, "100+"),
    ] {
        html.push_str(&option_html(
            &value.to_string(),
            label,
            filters.min_reviews == value,
        ));
    }
    html.push_str("</select></label></form>");
    html
}

fn option_html(value: &str, label: &str, selected: bool) -> String {
    format!(
        "<option value=\"{value}\"{selected}>{label}</option>",
        value = esc(value),
        label = esc(label),
        selected = if selected { " selected" } else { "" },
    )
}

fn game_sort_bar(sort: &str) -> String {
    let options = [
        ("score", "Score"),
        ("mean", "Simple mean"),
        ("reviews", "Reviews"),
        ("title", "Title"),
        ("released", "Newest release"),
    ];
    let mut html = String::from(
        "<nav class=\"sort\" aria-label=\"Sort by\"><span class=\"label\">Sort by</span>",
    );
    for (key, label) in options {
        let current_attr = if sort == key {
            " aria-current=\"true\""
        } else {
            ""
        };
        let dir_attr = if sort == key {
            format!(" data-dir=\"{}\"", default_sort_dir(key))
        } else {
            String::new()
        };
        html.push_str(&format!(
            "<button type=\"button\" data-sort=\"{key}\"{current_attr}{dir_attr}>{label}</button>",
            key = esc(key),
            current_attr = current_attr,
            dir_attr = dir_attr,
            label = esc(label),
        ));
    }
    html.push_str("</nav>");
    html
}

fn filters_are_active(filters: &GameFilters) -> bool {
    filters.platform != "all" || filters.year != "all" || filters.min_reviews != DEFAULT_MIN_REVIEWS
}

fn browse_controls(
    filters: &GameFilters,
    platforms: &[(String, String)],
    years: &[i32],
    sort: &str,
) -> String {
    let reset_hidden = if filters_are_active(filters) {
        ""
    } else {
        " hidden"
    };
    format!(
        "<div class=\"browse-controls\">\
           {filters}\
           <div class=\"browse-toolbar\">\
             {sort}\
             <button type=\"button\" class=\"filter-reset\" id=\"filter-reset\"{reset_hidden}>\
               Clear filters\
             </button>\
           </div>\
         </div>",
        filters = filter_bar(filters, platforms, years, sort),
        sort = game_sort_bar(sort),
        reset_hidden = reset_hidden,
    )
}

fn outlet_list(outlets: &[OutletView], sort: &str) -> String {
    let crumbs = breadcrumb(&[
        Crumb::new("Home", "/", false),
        Crumb::new("Outlets", "/outlets/", true),
    ]);
    if outlets.is_empty() {
        return format!(
            "{crumbs}<h1 class=\"page\">Outlets</h1>\
             <p class=\"lead\">Each review site&apos;s scoring habit—mean, spread, and the reviews behind them.</p>\
             <p class=\"empty\">No outlets yet.</p>"
        );
    }
    let mut html = format!(
        "{crumbs}<h1 class=\"page\">Outlets</h1>\
         <p class=\"lead\">Each review site has a raw habit ($\\mu_j$, $\\sigma_j$) and a shrunk habit ($\\mu'_j$, $\\sigma'_j$) pulled toward the catalog. Open one to see every review that built those numbers.</p>\
         <form class=\"outlet-search\" id=\"outlet-search\" role=\"search\">\
           <label>Search\
             <input type=\"search\" name=\"q\" placeholder=\"Search outlets\" autocomplete=\"off\" spellcheck=\"false\">\
           </label>\
         </form>\
         <p class=\"filter-meta\" id=\"outlet-search-meta\" hidden></p>",
    );
    html.push_str(&sort_bar(
        "/outlets",
        sort,
        "reviews",
        &[
            ("reviews", "Reviews"),
            ("mu_prime", "μ′"),
            ("mu", "μ"),
            ("name", "Name"),
        ],
    ));
    html.push_str("<div id=\"outlet-list\">");
    for outlet in outlets {
        let (count, score) = if outlet.n == 0 {
            (
                format!(
                    "{}, none scored",
                    count_label(outlet.reviews.len(), "review", "reviews")
                ),
                "—".to_string(),
            )
        } else {
            let count = count_label(outlet.n as usize, "review", "reviews");
            (
                format!(
                    "{count} · μ {mu} · σ {sigma} · μ′ {mu_p} · σ′ {sigma_p}",
                    mu = fmt_num(outlet.mu),
                    sigma = fmt_num(outlet.sigma),
                    mu_p = fmt_num(outlet.mu_prime),
                    sigma_p = fmt_num(outlet.sigma_prime),
                ),
                fmt_num(outlet.mu_prime),
            )
        };
        html.push_str(&format!(
            "<a class=\"row\" href=\"/outlet/{slug}/\" \
                data-title=\"{name_attr}\" data-reviews=\"{n}\" data-mu=\"{mu_n}\" data-mu-prime=\"{mu_p_n}\">\
               <span><strong>{name}</strong><small>{count}</small></span>\
               <span class=\"score\">{score}</span>\
             </a>",
            slug = esc(&outlet.slug),
            name = esc(&outlet.name),
            name_attr = esc(&outlet.name),
            count = count,
            n = outlet.n,
            score = score,
            mu_n = outlet.mu,
            mu_p_n = outlet.mu_prime,
        ));
    }
    html.push_str("</div>");
    html.push_str("<p class=\"empty\" id=\"outlet-empty\" hidden>No outlets match that search.</p>");
    html
}

fn linked_game_title(slug: &str, title: &str, published: &BTreeMap<String, String>) -> String {
    match published.get(slug) {
        Some(public) => format!(
            "<a href=\"/game/{slug}/\">{title}</a>",
            slug = esc(public),
            title = esc(title),
        ),
        None => esc(title).to_string(),
    }
}

fn outlet_page(outlet: &OutletView, sort: &str, published: &BTreeMap<String, String>) -> String {
    let unscored_outlet = outlet.slug == "kotaku" || outlet.n == 0;
    let visible = outlet
        .reviews
        .iter()
        .filter(|review| {
            crate::db::review_is_verifiable(
                review.review_url.as_deref(),
                review.archive_url.as_deref(),
            ) || review.verifiable
        })
        .count();
    let count = if unscored_outlet {
        if visible == 0 {
            "No verifiable reviews yet".to_string()
        } else {
            format!(
                "{}, none scored. Listed for the excerpt and the link",
                count_label(visible, "review", "reviews")
            )
        }
    } else {
        count_label(outlet.n as usize, "review", "reviews")
    };
    let mut reviews = String::from("<section class=\"reviews\"><h2>Reviews from this outlet</h2>");
    reviews.push_str(&sort_bar(
        &format!("/outlet/{}", outlet.slug),
        sort,
        "name",
        &[("name", "Game"), ("score", "Score"), ("z", "Z")],
    ));
    reviews.push_str("<div id=\"outlet-reviews\">");
    for review in outlet.reviews.iter().filter(|review| {
        !unscored_outlet
            && review.raw_score.is_some_and(|score| score.is_finite())
            && review.verifiable
    }) {
        let raw = presented_raw(
            &outlet.slug,
            review.raw_score,
            review.scale_max,
            review.raw_score_norm,
        );
        let mapped = crate::engine::map_z(review.z_score, outlet.mu_global);
        let excerpt = review
            .excerpt
            .as_deref()
            .filter(|text| !text.is_empty())
            .map(clip_excerpt)
            .filter(|text| !text.is_empty())
            .map(|text| format!("<p class=\"excerpt\">{}</p>", esc(&text)))
            .unwrap_or_default();
        let source = review_source(review.review_url.as_deref(), review.archive_url.as_deref());
        reviews.push_str(&format!(
            "<div class=\"review\" data-title=\"{game_attr}\" data-score=\"{score_n}\" data-z=\"{z_n}\">\
               <span><strong>{game}</strong>\
                 <small>{raw} → {norm} · \
                   <span data-z-meta>Z {z}</span>\
                   <span data-score-meta hidden>Score {mapped_sub}</span>\
                 </small>\
               </span>\
               <span data-score-display class=\"mapped\" title=\"This review&apos;s contribution to the game score\">Score {mapped_fig}</span>\
               <span data-z-display class=\"z\" hidden>Z {z}</span>\
               {excerpt}{source}\
             </div>",
            game = linked_game_title(&review.game_slug, &review.game_title, published),
            game_attr = esc(&review.game_title),
            raw = esc(&raw),
            norm = score_figure(review.raw_score_norm, "score-compact score-meta-num", ""),
            z = fmt_z(review.z_score),
            mapped_fig = score_figure(mapped, "score-compact", ""),
            mapped_sub = score_figure(mapped, "score-compact score-meta-num", ""),
            score_n = mapped,
            z_n = review.z_score,
            excerpt = excerpt,
            source = source,
        ));
    }
    reviews.push_str("</div></section>");
    if unscored_outlet {
        reviews.clear();
        let mut notes = String::new();
        for review in outlet.reviews.iter().filter(|review| review.verifiable) {
            notes.push_str(&unscored_card(
                &linked_game_title(&review.game_slug, &review.game_title, published),
                review.excerpt.as_deref(),
                review.review_url.as_deref(),
                "",
            ));
        }
        reviews.push_str(&unscored_section(&notes));
    } else {
        let mut notes = String::new();
        for review in outlet.reviews.iter().filter(|review| {
            !review.raw_score.is_some_and(|score| score.is_finite()) && review.verifiable
        }) {
            notes.push_str(&unscored_card(
                &linked_game_title(&review.game_slug, &review.game_title, published),
                review.excerpt.as_deref(),
                review.review_url.as_deref(),
                "",
            ));
        }
        reviews.push_str(&unscored_section(&notes));
    }
    let stats = if unscored_outlet {
        String::new()
    } else {
        format!(
            "<p class=\"lead\">μ<sub>j</sub> and σ<sub>j</sub> are this outlet&apos;s raw mean and spread. μ′<sub>j</sub> and σ′<sub>j</sub> are the shrunk values used when scoring a game—pulled toward the catalog so a thin history cannot dominate. See <a href=\"/score/\">how the score works</a>.</p>\
             <div class=\"stats\">\
               <div class=\"stat\"><span class=\"label\">Raw mean μ<sub>j</sub></span><span class=\"value\">{mu}</span></div>\
               <div class=\"stat\"><span class=\"label\">Raw spread σ<sub>j</sub></span><span class=\"value\">{sigma}</span></div>\
               <div class=\"stat\"><span class=\"label\">Shrunk mean μ′<sub>j</sub></span><span class=\"value\">{mu_p}</span></div>\
               <div class=\"stat\"><span class=\"label\">Shrunk spread σ′<sub>j</sub></span><span class=\"value\">{sigma_p}</span></div>\
             </div>",
            mu = fmt_num(outlet.mu),
            sigma = fmt_num(outlet.sigma),
            mu_p = fmt_num(outlet.mu_prime),
            sigma_p = fmt_num(outlet.sigma_prime),
        )
    };
    let baseline = if unscored_outlet {
        String::new()
    } else {
        format!(
            " Catalog baseline μ_global {mu_g}, σ_global {sigma_g}.",
            mu_g = fmt_num(outlet.mu_global),
            sigma_g = fmt_num(outlet.sigma_global),
        )
    };
    let crumbs = breadcrumb(&[
        Crumb::new("Home", "/", false),
        Crumb::new("Outlets", "/outlets/", false),
        Crumb::new(&outlet.name, &format!("/outlet/{}/", outlet.slug), true),
    ]);
    let country = outlet
        .country
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| format!(" · {}", esc(value)))
        .unwrap_or_default();
    format!(
        "{crumbs}<h1 class=\"page\">{name}</h1>\
         <p class=\"muted\">{count}{country}.{baseline}</p>\
         {stats}\
         {reviews}",
        crumbs = crumbs,
        name = esc(&outlet.name),
        count = count,
        country = country,
        baseline = baseline,
        stats = stats,
        reviews = reviews,
    )
}

fn cover_ph(large: bool) -> String {
    if large {
        "<span class=\"cover-ph cover-ph-lg\" aria-hidden=\"true\"></span>".to_string()
    } else {
        "<span class=\"cover-ph\" aria-hidden=\"true\"></span>".to_string()
    }
}

fn static_cover_exists(url_path: &str) -> bool {
    let trimmed = url_path.trim_start_matches('/');
    FsPath::new("static").join(trimmed).is_file()
}

fn cover_img(path: Option<&str>, large: bool, title: &str) -> String {
    let Some(path) = path.filter(|p| p.starts_with("/covers/") && !p.contains("..")) else {
        return cover_ph(large);
    };
    if !static_cover_exists(path) {
        return cover_ph(large);
    }
    let stem = path
        .rsplit('/')
        .next()
        .unwrap_or(path)
        .rsplit_once('.')
        .map(|(name, _)| name)
        .unwrap_or(path);
    let width = if large { 400 } else { 112 };
    let display_w = if large { 140 } else { 56 };
    let display_h = if large { 198 } else { 75 };
    let webp = format!("/covers/{stem}-{width}.webp");
    let avif = format!("/covers/{stem}-{width}.avif");
    // Only advertise derivatives that exist. Browsers pick <source> by type
    // support, not by successful load, so a missing webp/avif breaks the image.
    let mut sources = String::new();
    if static_cover_exists(&avif) {
        sources.push_str(&format!(
            "<source type=\"image/avif\" srcset=\"{avif}\">",
            avif = esc(&avif)
        ));
    }
    if static_cover_exists(&webp) {
        sources.push_str(&format!(
            "<source type=\"image/webp\" srcset=\"{webp}\">",
            webp = esc(&webp)
        ));
    }
    let alt = format!("Cover of {title}");
    let loading = if large { "eager" } else { "lazy" };
    let frame_class = if large {
        "cover-frame cover-frame--lg"
    } else {
        "cover-frame"
    };
    let img_class = if large { "cover cover-lg" } else { "cover" };
    format!(
        "<span class=\"{frame_class}\">\
           <picture>\
             {sources}\
             <img class=\"{img_class}\" src=\"{img}\" alt=\"{alt}\" width=\"{display_w}\" height=\"{display_h}\" loading=\"{loading}\" onerror=\"window.__scCoverFallback&&window.__scCoverFallback(this)\">\
           </picture>\
         </span>",
        frame_class = frame_class,
        sources = sources,
        img_class = img_class,
        img = esc(path),
        alt = esc(&alt),
        display_w = display_w,
        display_h = display_h,
        loading = loading,
    )
}

struct Crumb {
    name: String,
    path: String,
    current: bool,
}

impl Crumb {
    fn new(name: &str, path: &str, current: bool) -> Self {
        Self {
            name: name.to_string(),
            path: path.to_string(),
            current,
        }
    }
}

struct BestCatalog {
    hubs: BTreeSet<String>,
    years: BTreeSet<(String, i32)>,
}

struct PageCtx<'a> {
    games: &'a [GameView],
    catalog: &'a BestCatalog,
    slugs: &'a BTreeMap<String, String>,
}

fn breadcrumb(crumbs: &[Crumb]) -> String {
    let mut html = String::from("<nav aria-label=\"Breadcrumb\"><ol class=\"crumbs\">");
    for crumb in crumbs {
        html.push_str("<li>");
        if !html.ends_with("<ol class=\"crumbs\"><li>") {
            html.push_str("<span class=\"sep\" aria-hidden=\"true\">/</span>");
        }
        if crumb.current {
            html.push_str(&format!(
                "<span aria-current=\"page\">{}</span>",
                esc(&crumb.name)
            ));
        } else {
            html.push_str(&format!(
                "<a href=\"{}\">{}</a>",
                esc(&crumb.path),
                esc(&crumb.name)
            ));
        }
        html.push_str("</li>");
    }
    html.push_str("</ol></nav>");
    let mut items = Vec::new();
    for (index, crumb) in crumbs.iter().enumerate() {
        items.push(serde_json::json!({
            "@type": "ListItem",
            "position": index + 1,
            "name": crumb.name,
            "item": absolute_url(&crumb.path),
        }));
    }
    let value = serde_json::json!({
        "@context": "https://schema.org",
        "@type": "BreadcrumbList",
        "itemListElement": items,
    });
    let raw = serde_json::to_string(&value).unwrap_or_else(|_| "{}".into());
    html.push_str(&format!(
        "<script type=\"application/ld+json\">{}</script>",
        raw.replace('<', "\\u003c")
    ));
    html
}

fn absolute_url(path: &str) -> String {
    if path == "/" {
        return format!("{SITE_URL}/");
    }
    let path = if path.ends_with('/') {
        path.to_string()
    } else {
        format!("{path}/")
    };
    format!("{SITE_URL}{path}")
}

fn best_platform_keys() -> &'static [&'static str] {
    &[
        "ps5", "ps4", "ps3", "ps2", "ps1", "psp", "vita", "switch", "switch-2", "3ds", "ds",
        "wii", "wii-u", "gamecube", "n64", "pc", "xbox-series", "xbox-one", "xbox-360", "xbox",
        "ios",
    ]
}

/// A recent release stays out of /best/ until it has 10 reviews. Older games keep the 5-review lists.
fn best_eligible(game: &GameView) -> bool {
    if is_recent(game) {
        game.review_count >= 10
    } else {
        game.review_count >= 5
    }
}

fn scored_on<'a>(games: &'a [GameView], key: &str, year: i32) -> Vec<&'a GameView> {
    let mut picked: Vec<&GameView> = games
        .iter()
        .filter(|game| best_eligible(game) && released_on(game, key, year))
        .collect();
    picked.sort_by(|a, b| {
        b.agg_score
            .partial_cmp(&a.agg_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    picked
}

fn has_legacy_release(games: &[GameView], key: &str, year: i32) -> bool {
    games.iter().any(|game| {
        game.release_year == Some(year)
            && game
                .platforms
                .iter()
                .any(|platform| platform_key(platform) == key)
    })
}

fn best_catalog(games: &[GameView]) -> BestCatalog {
    let mut hubs = BTreeSet::new();
    let mut years = BTreeSet::new();
    let year_list = collect_years(games);
    let platform_keys = collect_platforms(games);
    for (key, _) in platform_keys
        .iter()
        .filter(|(key, _)| best_platform_keys().contains(&key.as_str()))
    {
        let mut linked = false;
        let mut legacy = false;
        for year in &year_list {
            if scored_on(games, key, *year).len() < 5 {
                if has_legacy_release(games, key, *year) {
                    legacy = true;
                }
                continue;
            }
            linked = true;
            years.insert((key.clone(), *year));
        }
        if linked || legacy {
            hubs.insert(key.clone());
        }
    }
    BestCatalog { hubs, years }
}

/// Same assignment `render_all_pages` uses, so a link never points at a slug redirect.
fn published_slugs(games: &[GameView]) -> BTreeMap<String, String> {
    let mut order: Vec<&GameView> = games.iter().collect();
    order.sort_by(|a, b| {
        b.agg_score
            .partial_cmp(&a.agg_score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.title.cmp(&b.title))
    });
    let mut used = BTreeSet::new();
    let mut map = BTreeMap::new();
    for game in order {
        let mut slug = public_slug(&game.slug, &game.title);
        if !used.insert(slug.clone()) {
            slug = game.slug.clone();
        }
        map.insert(game.slug.clone(), slug);
    }
    map
}

fn published_slug(game: &GameView, ctx: &PageCtx<'_>) -> String {
    ctx.slugs
        .get(&game.slug)
        .cloned()
        .unwrap_or_else(|| public_slug(&game.slug, &game.title))
}

fn release_keys(game: &GameView) -> Vec<String> {
    let mut keys = catalog_port_keys(game);
    for (key, _) in &game.platform_years {
        if !keys.contains(key) {
            keys.push(key.clone());
        }
    }
    keys.sort();
    keys.dedup();
    keys
}

/// Year `released_on` would accept for this platform.
fn platform_release_year(game: &GameView, platform: &str) -> Option<i32> {
    if !game.platform_years.is_empty() {
        return game
            .platform_years
            .iter()
            .find(|(key, _)| key == platform)
            .map(|(_, year)| *year);
    }
    let year = game.release_year?;
    if year >= platform_launch_year(platform)
        && game
            .platforms
            .iter()
            .any(|item| platform_key(item) == platform)
    {
        Some(year)
    } else {
        None
    }
}

/// Oldest platform that already has a `/best/{key}/` hub.
/// A year list beats a hub-only crumb. The platform key breaks the rest.
fn primary_release(game: &GameView, catalog: &BestCatalog) -> Option<(String, i32, bool)> {
    let mut candidates = Vec::new();
    for key in release_keys(game) {
        if !catalog.hubs.contains(&key) {
            continue;
        }
        let Some(year) = platform_release_year(game, &key) else {
            continue;
        };
        let year_page = catalog.years.contains(&(key.clone(), year));
        candidates.push((year_page, year, key));
    }
    candidates.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then(a.1.cmp(&b.1))
            .then(a.2.cmp(&b.2))
    });
    let (year_page, year, key) = candidates.into_iter().next()?;
    Some((key, year, year_page))
}

fn game_crumbs(game: &GameView, ctx: &PageCtx<'_>) -> String {
    let slug = published_slug(game, ctx);
    let mut crumbs = vec![Crumb::new("Home", "/", false)];
    if let Some((key, year, year_page)) = primary_release(game, ctx.catalog) {
        let hub = format!("/best/{key}/");
        crumbs.push(Crumb::new(&platform_label(&key), &hub, false));
        let year_path = if year_page {
            format!("/best/{key}/{year}/")
        } else {
            hub
        };
        crumbs.push(Crumb::new(&year.to_string(), &year_path, false));
    }
    crumbs.push(Crumb::new(&game.title, &format!("/game/{slug}/"), true));
    breadcrumb(&crumbs)
}

fn more_from_html(game: &GameView, ctx: &PageCtx<'_>) -> String {
    let mut html = String::new();
    for key in release_keys(game) {
        let Some(year) = platform_release_year(game, &key) else {
            continue;
        };
        if !ctx.catalog.years.contains(&(key.clone(), year)) {
            continue;
        }
        let label = platform_label(&key);
        let path = format!("/best/{key}/{year}/");
        html.push_str(&format!(
            "<section class=\"related\"><h2>More from {year} on {label}</h2><div>\
               <a class=\"row\" href=\"{path}\"><span><strong>Best {label} games of {year}</strong></span></a>\
             </div></section>",
            label = esc(&label),
            path = esc(&path),
        ));
    }
    html
}

fn similar_games<'a>(game: &GameView, games: &'a [GameView]) -> Vec<&'a GameView> {
    let (Some(year), Some(score)) = (game.release_year, game.agg_score) else {
        return Vec::new();
    };
    if !score.is_finite() {
        return Vec::new();
    }
    let mut peers: Vec<&GameView> = games
        .iter()
        .filter(|peer| {
            peer.slug != game.slug
                && peer.release_year == Some(year)
                && peer.agg_score.is_some_and(|value| value.is_finite())
        })
        .collect();
    peers.sort_by(|a, b| {
        let left = (a.agg_score.unwrap_or(0.0) - score).abs();
        let right = (b.agg_score.unwrap_or(0.0) - score).abs();
        left.total_cmp(&right)
            .then_with(|| public_slug(&a.slug, &a.title).cmp(&public_slug(&b.slug, &b.title)))
            .then_with(|| a.slug.cmp(&b.slug))
    });
    peers.truncate(6);
    peers
}

fn similar_html(game: &GameView, ctx: &PageCtx<'_>) -> String {
    let peers = similar_games(game, ctx.games);
    if peers.is_empty() {
        return String::new();
    }
    let mut html = String::from("<section class=\"related\"><h2>Similar scores</h2><div>");
    for peer in peers {
        let slug = published_slug(peer, ctx);
        html.push_str(&format!(
            "<a class=\"row\" href=\"/game/{slug}/\"><span><strong>{title}</strong></span>{score}</a>",
            slug = esc(&slug),
            title = esc(&peer.title),
            score = score_figure(peer.agg_score.unwrap_or(0.0), "score score-compact", ""),
        ));
    }
    html.push_str("</div></section>");
    html
}

/// Links between a DLC/expansion page and its base game (issue #35).
fn expansion_links_html(game: &GameView, ctx: &PageCtx<'_>) -> String {
    let mut html = String::new();
    if let Some(parent_slug) = game.parent_slug.as_deref() {
        if let Some(parent) = ctx.games.iter().find(|other| other.slug == parent_slug) {
            html.push_str(&format!(
                "<p class=\"muted expansion-link\">Expansion for <a href=\"/game/{slug}/\">{title}</a></p>",
                slug = esc(&published_slug(parent, ctx)),
                title = esc(&parent.title),
            ));
        }
    }
    let mut children: Vec<&GameView> = ctx
        .games
        .iter()
        .filter(|other| other.parent_slug.as_deref() == Some(game.slug.as_str()) && other.slug != game.slug)
        .collect();
    children.sort_by(|a, b| a.title.cmp(&b.title));
    if !children.is_empty() {
        let links: Vec<String> = children
            .iter()
            .map(|child| {
                format!(
                    "<a href=\"/game/{slug}/\">{title}</a>",
                    slug = esc(&published_slug(child, ctx)),
                    title = esc(&child.title),
                )
            })
            .collect();
        let label = if children.len() == 1 { "Expansion" } else { "Expansions" };
        html.push_str(&format!(
            "<p class=\"muted expansion-link\">{label}: {}</p>",
            links.join(", ")
        ));
    }
    html
}

fn game_page(game: &GameView, sort: &str, ctx: &PageCtx<'_>) -> String {
    let scored = game.reviews.iter().filter(|review| counts_for_score(review)).count();
    let under_floor = under_review_floor(game);
    let score = if under_floor { None } else { adjusted_score(game) };
    let count = count_label(scored, "review", "reviews");
    let cover = cover_img(game.cover_path.as_deref(), true, &game.title);
    let synopsis = game
        .synopsis
        .as_deref()
        .map(|raw| decode_entities(&clean_synopsis(raw)))
        .filter(|text| !text.is_empty())
        .map(|text| format!("<p class=\"synopsis\">{}</p>", esc(&text)))
        .unwrap_or_default();
    let mut meta_bits = Vec::new();
    if let Some(day) = game
        .released_on
        .as_deref()
        .filter(|value| ordinal_date(value).is_some())
    {
        meta_bits.push(format_release_day(day));
    } else {
        if let Some(year) = game.release_year {
            meta_bits.push(year.to_string());
        }
        if let Some(approx) = game
            .release_approx
            .as_deref()
            .map(str::trim)
            .filter(|label| !label.is_empty())
        {
            if game.release_year.map(|year| year.to_string()).as_deref() != Some(approx) {
                meta_bits.push(approx.to_string());
            }
        }
    }
    if !game.platforms.is_empty() {
        meta_bits.push(
            game.platforms
                .iter()
                .map(|platform| platform_label(&platform_key(platform)))
                .collect::<Vec<_>>()
                .join(", "),
        );
    }
    let meta = if meta_bits.is_empty() {
        String::new()
    } else {
        format!(
            "<p class=\"muted\">{}</p>",
            esc(&meta_bits.join(" · "))
        )
    };
    let catalog_ports = catalog_port_keys(game);
    let tagged: Vec<(&ReviewView, Vec<String>)> = game
        .reviews
        .iter()
        .filter(|review| is_public_outlet(&review.outlet_slug))
        .map(|review| (review, review_port_keys(review, &catalog_ports)))
        .collect();
    let mut reviews = String::from(
        "<section class=\"reviews\" id=\"panel-critics\" role=\"tabpanel\" aria-labelledby=\"tab-critics\">\
         <h2 class=\"ur-visually-hidden\">Outlet reviews</h2>",
    );
    let reviewed_ports: Vec<(&String, Option<f64>, usize)> = catalog_ports
        .iter()
        .filter_map(|key| {
            let (port_score, count) = port_stat(&tagged, game.mu_global, Some(key));
            (count > 0).then_some((key, port_score, count))
        })
        .collect();
    if !reviewed_ports.is_empty() {
        reviews.push_str(
            "<div class=\"port-filter\" id=\"port-filter\" role=\"group\" aria-label=\"Filter by platform\">",
        );
        reviews.push_str(&port_chip("all", "All", score, scored, true));
        for (key, port_score, count) in reviewed_ports {
            reviews.push_str(&port_chip(key, &platform_label(key), port_score, count, false));
        }
        reviews.push_str("</div>");
        reviews.push_str("<p class=\"port-filter-meta\" id=\"port-filter-meta\"></p>");
    }
    reviews.push_str(&sort_bar(
        &format!("/game/{}", game.slug),
        sort,
        "name",
        &[
            ("name", "Outlet"),
            ("score", "Score"),
            ("z", "Z"),
            ("newest", "Newest"),
        ],
    ));
    reviews.push_str("<div id=\"game-reviews\">");
    for (review, keys) in tagged.iter().filter(|(review, _)| counts_for_score(review)) {
        let raw = presented_raw(
            &review.outlet_slug,
            review.raw_score,
            review.scale_max,
            review.raw_score_norm,
        );
        let mapped = crate::engine::map_z(review.z_score, game.mu_global);
        let excerpt = review
            .excerpt
            .as_deref()
            .filter(|text| !text.is_empty())
            .map(clip_excerpt)
            .filter(|text| !text.is_empty())
            .map(|text| format!("<p class=\"excerpt\">{}</p>", esc(&text)))
            .unwrap_or_default();
        let source = review_source(review.review_url.as_deref(), review.archive_url.as_deref());
        let plats = keys.join(" ");
        let reviewed_attr = review
            .reviewed_on
            .as_deref()
            .filter(|value| ordinal_date(value).is_some())
            .unwrap_or("");
        let byline = review_byline(review);
        reviews.push_str(&format!(
            "<div class=\"review\" data-title=\"{outlet_attr}\" data-score=\"{score_n}\" data-z=\"{z_n}\" \
               data-mapped=\"{mapped_n}\" data-raw-norm=\"{norm_n}\" data-platforms=\"{plats}\" \
               data-reviewed=\"{reviewed}\">\
               <span><strong><a href=\"/outlet/{outlet_slug}/\">{outlet}</a></strong>\
                 <small>{raw} → {norm} · \
                   <span data-z-meta>Z {z}</span>\
                   <span data-score-meta hidden>Score {mapped_sub}</span>{byline}\
                 </small>\
               </span>\
               <span data-score-display class=\"mapped\" title=\"This outlet&apos;s contribution to the game score\">Score {mapped_fig}</span>\
               <span data-z-display class=\"z\" hidden>Z {z}</span>\
               {excerpt}{source}\
             </div>",
            outlet_slug = esc(&review.outlet_slug),
            outlet = esc(&review.outlet_name),
            outlet_attr = esc(&review.outlet_name),
            raw = esc(&raw),
            norm = score_figure(review.raw_score_norm, "score-compact score-meta-num", ""),
            z = fmt_z(review.z_score),
            mapped_fig = score_figure(mapped, "score-compact", ""),
            mapped_sub = score_figure(mapped, "score-compact score-meta-num", ""),
            score_n = mapped,
            z_n = review.z_score,
            mapped_n = mapped,
            norm_n = review.raw_score_norm,
            plats = esc(&plats),
            reviewed = esc(reviewed_attr),
            byline = byline,
            excerpt = excerpt,
            source = source,
        ));
    }
    reviews.push_str("</div></section>");
    let mut notes = String::new();
    for (review, keys) in tagged.iter().filter(|(review, _)| {
        // Content mismatches keep an openable URL but verifiable=0; hide them.
        !counts_for_score(review) && review.verifiable
    }) {
        notes.push_str(&unscored_card(
            &format!(
                "<a href=\"/outlet/{slug}/\">{name}</a>",
                slug = esc(&review.outlet_slug),
                name = esc(&review.outlet_name),
            ),
            review.excerpt.as_deref(),
            review.review_url.as_deref(),
            &keys.join(" "),
        ));
    }
    reviews.push_str(&unscored_section(&notes));
    let crumbs = game_crumbs(game, ctx);
    let more = more_from_html(game, ctx);
    let similar = similar_html(game, ctx);
    let (score_html, hero_aria) = match score {
        Some(value) => (
            score_figure(
                value,
                "score-hero-value score-compact",
                &format!("id=\"score-hero-value\" data-score=\"{value}\""),
            ),
            format!("SourceCritic score {}", fmt_score(value)),
        ),
        None => (
            "<span class=\"score-hero-value score-compact\" id=\"score-hero-value\">No score yet</span>"
                .to_string(),
            "No score yet".to_string(),
        ),
    };
    let mean = if under_floor {
        None
    } else {
        game.simple_mean.filter(|value| value.is_finite())
    };
    let hero_meta = if under_floor {
        "No scored reviews yet".to_string()
    } else {
        match mean {
            Some(mean) => format!(
                "Simple mean {mean} · {count}{provisional}",
                mean = score_figure(mean, "score-compact score-meta-num", ""),
                count = count,
                provisional = early_badge(scored as i64, is_recent(game)),
            ),
            None if scored == 0 => "No scored reviews yet".to_string(),
            None => format!(
                "{count}{provisional}",
                provisional = early_badge(scored as i64, is_recent(game))
            ),
        }
    };
    let scored_reviews: Vec<&ReviewView> = game
        .reviews
        .iter()
        .filter(|review| counts_for_score(review))
        .collect();
    let consensus_score = if under_floor || scored_reviews.is_empty() {
        None
    } else {
        score
    };
    let critics_say = super::consensus::critics_say_section(
        &game.title,
        consensus_score,
        &scored_reviews,
    );
    format!(
        "{crumbs}<div class=\"game-hero\">{cover}<div class=\"text\">\
           <h1 class=\"page\">{title}</h1>\
           <div class=\"score-hero\" aria-label=\"{hero_aria}\">\
             {score_html}\
             <span class=\"score-hero-copy\">\
               <span class=\"score-hero-label\">SourceCritic score</span>\
               <span class=\"score-hero-meta\" id=\"score-hero-meta\" data-mean=\"{mean_n}\" data-count=\"{scored}\" data-provisional=\"{provisional_flag}\">{hero_meta}</span>\
             </span>\
           </div>\
           <div class=\"hero-user-score\" id=\"hero-user-score\">\
             <span class=\"hero-user-value\" data-hero-user-value>—</span>\
             <span class=\"hero-user-copy\">\
               <span class=\"hero-user-label\">User score</span>\
               <span class=\"hero-user-meta\" data-hero-user-meta>No user score yet</span>\
             </span>\
             <a class=\"hero-user-cta\" href=\"#user-reviews\">Write a review</a>\
           </div>\
           <span class=\"source-seal\" id=\"source-seal\" hidden></span>\
           {buy}\
           {synopsis}\
           {meta}\
           {expansions}\
           <p class=\"lead\">The published score is adjusted by each outlet&apos;s history. See <a href=\"/score/\">how the score works</a>.</p>\
         </div></div>\
         {critics_say}\
         <div class=\"reviews-tabs\" id=\"reviews-tabs\">\
           <div class=\"reviews-tablist\" id=\"reviews-tablist\" role=\"tablist\" aria-label=\"Review sections\">\
             <button type=\"button\" class=\"reviews-tab\" id=\"tab-critics\" role=\"tab\" aria-selected=\"true\" aria-controls=\"panel-critics\">Critic reviews <span class=\"tab-count\">({scored})</span></button>\
             <button type=\"button\" class=\"reviews-tab\" id=\"tab-users\" role=\"tab\" aria-selected=\"false\" aria-controls=\"user-reviews\">User reviews<span class=\"tab-count\" id=\"tab-users-count\"></span></button>\
           </div>\
           {reviews}\
           {user_reviews}\
         </div>\
         {more}\
         {similar}\
         {ad}",
        crumbs = crumbs,
        title = esc(&game.title),
        hero_aria = esc(&hero_aria),
        score_html = score_html,
        mean_n = mean.unwrap_or(0.0),
        scored = scored,
        provisional_flag = if scored > 0 && scored < 10 { "1" } else { "0" },
        hero_meta = hero_meta,
        buy = buy_block(&game.title, &game.platforms),
        ad = ad_unit("ad-game rect", "280px"),
        synopsis = synopsis,
        meta = meta,
        expansions = expansion_links_html(game, ctx),
        cover = cover,
        critics_say = critics_say,
        reviews = reviews,
        user_reviews = user_reviews_section(&game.slug, &catalog_ports, score, scored),
        more = more,
        similar = similar,
    )
}

/// Keyed by the DB slug: the published slug can swap when two titles collide.
fn user_reviews_section(
    slug: &str,
    catalog_ports: &[String],
    critic_score: Option<f64>,
    critic_count: usize,
) -> String {
    let platforms_json = serde_json::to_string(
        &catalog_ports
            .iter()
            .map(|key| serde_json::json!({ "key": key, "label": platform_label(key) }))
            .collect::<Vec<_>>(),
    )
    .unwrap_or_else(|_| "[]".to_string());
    let critic_score_attr = critic_score
        .filter(|value| value.is_finite())
        .map(|value| value.to_string())
        .unwrap_or_default();
    format!(
        "<section class=\"user-reviews\" id=\"user-reviews\" role=\"tabpanel\" aria-labelledby=\"tab-users\" hidden \
           data-game-slug=\"{slug}\" \
           data-game-platforms=\"{platforms}\" \
           data-critic-score=\"{critic_score_attr}\" \
           data-critic-count=\"{critic_count}\" \
           data-api-base=\"{api}\" data-turnstile-sitekey=\"{key}\">\
           <h2 class=\"ur-visually-hidden\">User reviews</h2>\
           <p class=\"ur-lede\">Player scores, kept separate from the SourceCritic score.</p>\
           <div class=\"ur-body\" aria-live=\"polite\">\
             <p class=\"ur-muted\">Loading user reviews...</p>\
           </div>\
           <noscript><p class=\"ur-muted\">Enable JavaScript to read and write user reviews.</p></noscript>\
         </section>",
        slug = esc(slug),
        platforms = esc(&platforms_json),
        critic_score_attr = esc(&critic_score_attr),
        critic_count = critic_count,
        api = esc(USER_REVIEWS_API_BASE),
        key = esc(TURNSTILE_SITE_KEY),
    )
}

fn user_reviews_script_tag() -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in USER_REVIEWS_JS.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!(
        "<script defer src=\"/{USER_REVIEWS_JS_PATH}?v={:08x}\"></script>",
        hash as u32
    )
}

fn account_script_tag() -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in ACCOUNT_JS.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!(
        "<script defer src=\"/{ACCOUNT_JS_PATH}?v={:08x}\"></script>",
        hash as u32
    )
}

fn account_seo() -> Seo {
    Seo {
        description: "Manage your SourceCritic account, display name, and user reviews.".into(),
        extra_head: "<meta name=\"robots\" content=\"noindex,follow\">".into(),
        ..Seo::default()
    }
}

fn account_page() -> String {
    format!(
        "<h1 class=\"page\">Account</h1>\
         <p class=\"lead\">Manage your display name, review history, and account settings.</p>\
         <section class=\"acct-wrap\" id=\"account-root\" data-api-base=\"{api}\">\
           <div class=\"acct-body\" aria-live=\"polite\">\
             <p class=\"acct-muted\">Loading your account…</p>\
           </div>\
           <noscript><p class=\"acct-muted\">Account management needs JavaScript enabled.</p></noscript>\
         </section>\
         {script}",
        api = esc(USER_REVIEWS_API_BASE),
        script = account_script_tag(),
    )
}

fn step(n: u8, title: &str, prose: &str, math: &str, code: &str) -> String {
    format!(
        "<article class=\"step\">\
           <p class=\"step-label\">Step {n}</p>\
           <h2>{title}</h2>\
           <p>{prose}</p>\
           <div class=\"panel\">\
             <div class=\"block math\"><span class=\"tag\">Math</span><div class=\"tex\">{math}</div></div>\
             <div class=\"block code\"><span class=\"tag\">Code</span><code>{code}</code></div>\
           </div>\
         </article>",
        title = esc(title),
        prose = prose,
        math = math,
        code = esc(code),
    )
}

fn about_page() -> String {
    let contact_faq = match CONTACT_EMAIL {
        Some(_) => {
            "There is no public submit form yet. If a score looks wrong, an outlet is missing, or a link is broken, email us with the game, outlet, and what should change."
        }
        None => {
            "There is no public submit form yet. A contact address is coming soon—until then, corrections are not open to the public."
        }
    };

    let mut contact_block = String::from(
        "<p class=\"lead\">Bugs, missing games, methodology questions, or press—write and we will get back when we can.</p>",
    );
    let mut contact_actions = String::new();
    match CONTACT_EMAIL {
        Some(email) => {
            let mailto = format!("mailto:{email}");
            contact_block.push_str(&format!(
                "<p>Email <a href=\"{mailto}\">{email}</a>.</p>",
                mailto = esc(&mailto),
                email = esc(email),
            ));
            contact_actions.push_str(&format!(
                "<a href=\"{mailto}\">Send an email</a>",
                mailto = esc(&mailto),
            ));
        }
        None => contact_block.push_str(
            "<p class=\"muted\">No contact address yet. Check back here when one is ready.</p>",
        ),
    }
    if let Some(url) = GITHUB_URL {
        contact_block.push_str(&format!(
            "<p>Source and issues on <a href=\"{url}\" rel=\"noopener noreferrer\" target=\"_blank\">GitHub</a>.</p>",
            url = esc(url),
        ));
        contact_actions.push_str(&format!(
            "<a href=\"{url}\" rel=\"noopener noreferrer\" target=\"_blank\">GitHub</a>",
            url = esc(url),
        ));
    }
    if !contact_actions.is_empty() {
        contact_block.push_str("<div class=\"about-actions\">");
        contact_block.push_str(&contact_actions);
        contact_block.push_str("</div>");
    }

    format!(
        "<h1 class=\"page\">FAQ &amp; contact</h1>\
         <p class=\"lead\">Answers to common questions and how to reach us.</p>\
         <section class=\"about-block\" aria-labelledby=\"faq-heading\">\
           <h2 id=\"faq-heading\">FAQ</h2>\
           <p class=\"lead\">Short answers. For the math, see <a href=\"/score/\">how the score works</a>.</p>\
           <div class=\"faq\">\
             <details open>\
               <summary>What is SourceCritic?</summary>\
               <p>SourceCritic aggregates critic reviews into a single 0–100 score. Unlike a plain average, each outlet is judged against <em>its own</em> scoring habit, so a soft 70 and a harsh 70 are not treated as the same signal.</p>\
             </details>\
             <details>\
               <summary>How is the score calculated?</summary>\
               <p>Every review is normalized to 0–100, compared to that outlet&apos;s history as a $z$-score, mapped back to 0–100, then averaged one vote per outlet. The full walkthrough is on <a href=\"/score/\">The score</a>.</p>\
             </details>\
             <details>\
               <summary>Where do the reviews come from?</summary>\
               <p>Game metadata (name, platforms, dates, covers, synopsis) comes from the official IGDB API, powered by Twitch, or from RAWG when IGDB credentials are not configured. We do not copy covers or synopsis text from Metacritic or the PlayStation Store. Reviews are collected from each outlet: RSS and sitemap URLs listed in outlets.json, plus schema.org Review markup (reviewRating, author, datePublished). The crawler identifies itself as SourceCriticBot/1.0 (+{SITE_URL}/about/), respects robots.txt, waits a few seconds between requests to the same domain, and keeps a cache. Only the score, a one- or two-sentence excerpt, the date, the author, and the canonical URL are stored. A review is attached to a game by normalized title plus IGDB id; ambiguous matches wait in review_queue.json. OpenCritic and Metacritic are not requested. OpenCritic Recommend % and Metacritic Users are not shown.</p>\
             </details>\
             <details>\
               <summary>Can I submit or correct a review?</summary>\
               <p>{contact_faq}</p>\
             </details>\
             <details>\
               <summary>Is SourceCritic affiliated with Metacritic or the outlets?</summary>\
               <p>No. SourceCritic is an independent project. Outlet names and scores belong to their publishers; we only re-score and present them under our method.</p>\
             </details>\
           </div>\
         </section>\
         <section class=\"about-block\" id=\"contact\" aria-labelledby=\"contact-heading\">\
           <h2 id=\"contact-heading\">Contact</h2>\
           {contact_block}\
           {newsletter}\
         </section>",
        contact_faq = contact_faq,
        contact_block = contact_block,
        newsletter = newsletter_form(),
    )
}

#[allow(dead_code)]
#[allow(dead_code)]
fn is_hub_url(url: &str) -> bool {
    let Some(after_scheme) = url.split("://").nth(1) else {
        return true;
    };
    let cut = after_scheme.find(['?', '#']).unwrap_or(after_scheme.len());
    let path = &after_scheme[..cut];
    let query = if cut < after_scheme.len() { &after_scheme[cut + 1..] } else { "" };
    let mut parts: Vec<String> = path
        .split('/')
        .filter(|part| !part.is_empty())
        .skip(1)
        .map(|part| part.to_ascii_lowercase())
        .collect();
    const LOCALES: &[&str] = &["en", "uk", "au", "us", "br", "fr", "de", "es", "jp"];
    while parts.first().is_some_and(|part| LOCALES.contains(&part.as_str())) {
        parts.remove(0);
    }
    if parts.is_empty() {
        return query.is_empty();
    }
    const SECTIONS: &[&str] = &[
        "xbox",
        "playstation",
        "pc",
        "nintendo",
        "switch",
        "ps5",
        "ps4",
        "ps3",
        "reviews",
        "review",
        "gaming",
        "games",
        "video-games",
        "news",
        "404",
        "review-guidelines",
        "casino-sites",
        "actualite.html",
    ];
    let last = parts[parts.len() - 1].as_str();
    if last.contains("suspendedpage")
        || last == "404"
        || last == "review-guidelines"
        || last == "casino-sites"
        || last == "actualite.html"
    {
        return true;
    }
    parts.iter().all(|part| SECTIONS.contains(&part.as_str()))
}

fn verifiable_url(url: Option<&str>) -> bool {
    crate::db::openable_original(url)
}

fn review_source(review_url: Option<&str>, archive_url: Option<&str>) -> String {
    if let Some(url) = review_url.filter(|url| crate::db::openable_original(Some(url))) {
        return format!(
            "<p class=\"source\"><a href=\"{url}\" rel=\"noopener noreferrer\" target=\"_blank\">Read original review</a></p>",
            url = esc(url),
        );
    }
    if let Some(url) = archive_url.filter(|url| crate::db::openable_archive(Some(url))) {
        return format!(
            "<p class=\"source\"><a href=\"{url}\" rel=\"noopener noreferrer\" target=\"_blank\">Read archived review</a></p>",
            url = esc(url),
        );
    }
    String::new()
}

fn original_source(url: Option<&str>) -> String {
    review_source(url, None)
}

fn unscored_card(
    title_html: &str,
    excerpt: Option<&str>,
    url: Option<&str>,
    platforms: &str,
) -> String {
    let excerpt = excerpt
        .filter(|text| !text.is_empty())
        .map(clip_excerpt)
        .filter(|text| !text.is_empty())
        .map(|text| format!("<p class=\"excerpt\">{}</p>", esc(&text)))
        .unwrap_or_default();
    // Unverifiable scored rows are hidden entirely; this path is Kotaku / no-number notes.
    let (status, source) = if verifiable_url(url) {
        ("No score", original_source(url))
    } else {
        return String::new();
    };
    format!(
        "<div class=\"unscored\" data-platforms=\"{platforms}\"><span><strong>{title_html}</strong><small>{status}</small></span>{excerpt}{source}</div>",
        platforms = esc(platforms),
    )
}

fn unscored_section(cards: &str) -> String {
    if cards.is_empty() {
        return String::new();
    }
    format!(
        "<section class=\"reviews\" id=\"unscored-reviews\"><h2>Reviews without a score</h2>\
         <p class=\"muted\">These stay out of the score because no numeric grade was published.</p>\
         {cards}</section>"
    )
}

fn method_page() -> String {
    let mut body = String::from(
        "<h1 class=\"page\">How the score is calculated</h1>\
         <p class=\"lead\">Pipeline: put every review on 0–100, measure how far it sits from <em>that outlet&apos;s</em> habit, convert each deviation back to 0–100, then average those mapped scores. Math first, then the code.</p>\
         <div class=\"walk\">",
    );

    body.push_str(&step(
        1,
        "Put every score on one scale",
        "Reviews arrive as 8/10, 4/5, or 80/100. Convert every review to the same continuous scale from 0 to 100 <em>before</em> any mean, spread, or $z$-score. Everything below uses these $x$ values only—never mixed raw scales.",
        r"$$
x = \frac{\mathrm{raw}}{\mathrm{scale}_{\max}} \times 100
$$
$$
\frac{8}{10}\times 100 = 80,\qquad \frac{4}{5}\times 100 = 80
$$",
        "def normalize(score, scale):\n    return score / scale * 100",
    ));

    body.push_str(&step(
        2,
        "Estimate how each outlet usually scores",
        "An <em>outlet</em> is a review site—call one of them $j$. Every score here is already on 0–100 from step 1; we write those scores as $x$.<br><br>First look at the whole catalog: $\\mu_{\\mathrm{global}}$ is the average of every $x$, and $\\sigma_{\\mathrm{global}}$ is how spread out those catalog scores are. That pair is the “typical critic” baseline.<br><br>Then look only at outlet $j$. Let $n_j$ be how many reviews it has, $\\mu_j$ the average of its own scores, and $\\sigma_j$ how spread out those scores are. Blend $\\mu_j$ and $\\sigma_j$ toward the catalog baseline so a thin history cannot dominate: $C = 30$ is how hard the catalog pulls. The results are $\\mu'_j$ (adjusted usual score) and $\\sigma'_j$ (adjusted spread, never below 5). Those two numbers are the habit used in the next step.",
        r"Catalog baseline — mean and spread of every $x$:
$$
\mu_{\mathrm{global}} = \mathrm{mean}(x),\qquad
\sigma_{\mathrm{global}} = \mathrm{std}(x)
$$
Outlet $j$ — blend its own mean $\mu_j$ and spread $\sigma_j$ toward that baseline, weighted by its review count $n_j$:
$$
\mu'_j = \frac{n_j\,\mu_j + C\,\mu_{\mathrm{global}}}{n_j + C}
$$
$$
\sigma'_j = \max\!\left(5,\;\frac{n_j\,\sigma_j + C\,\sigma_{\mathrm{global}}}{n_j + C}\right)
$$
$$
C = 30
$$",
        "# Catalog baseline from every review\nmu_global, sigma_global = mean_std(all_x)\n\n# Blend outlet j toward that baseline\n# n = how many reviews this outlet has (n_j)\ndef outlet_habit(n, mu, sigma, mu_global, sigma_global):\n    mu_adj = (n * mu + 30 * mu_global) / (n + 30)\n    sigma_adj = max(5, (n * sigma + 30 * sigma_global) / (n + 30))\n    return mu_adj, sigma_adj",
    ));

    body.push_str(&step(
        3,
        "Deviation vs the same outlet",
        "For each review, compute how far that score sits from <em>the same outlet&apos;s</em> adjusted habit—not from the global mean, and not from other outlets. $Z &gt; 0$ means better than that outlet usually gives. $Z &lt; 0$ means worse.",
        r"$$
Z_{i,j} = \frac{x_{i,j} - \mu'_j}{\sigma'_j}
$$
One $Z$ per outlet covering the game. Do not average the $Z$ values yet.",
        "def z(score, mean_adj, spread_adj):\n    # score and mean_adj are both on the 0-100 scale from step 1.\n    return (score - mean_adj) / spread_adj",
    ));

    body.push_str(&step(
        4,
        "Convert each deviation to 0–100",
        "Map <em>each</em> outlet $Z$ onto the published scale before mixing outlets. The center is the catalog mean $\\mu_{\\mathrm{global}}$ from step 2—so a typical review for its outlet ($Z=0$) lands near how critics score games overall, not at a fixed 50. Width $\\sigma_{\\mathrm{target}} = 10$ (each $+1$ in $Z$ moves that outlet&apos;s score by 10 points). Clamp anything outside $0$–$100$.",
        r"For each outlet $j$ covering game $i$:
$$
\mathrm{Score}_{i,j} = \mathrm{clamp}\!\left(\mu_{\mathrm{global}} + Z_{i,j}\cdot\sigma_{\mathrm{target}},\; 0,\; 100\right)
$$
$$
\sigma_{\mathrm{target}} = 10
$$
Examples when $\mu_{\mathrm{global}} = 65$:
$$
Z=0 \Rightarrow 65,\qquad
Z=1 \Rightarrow 75,\qquad
Z=-1.5 \Rightarrow 50
$$",
        "SIGMA_TARGET = 10  # +1 Z => +10 points for that outlet\n\ndef map_z(z, mu_global):\n    # Typical review (Z=0) lands on the catalog mean, not 50.\n    return min(100, max(0, mu_global + z * SIGMA_TARGET))",
    ));

    body.push_str(&step(
        5,
        "Average the converted scores",
        "Only now combine outlets: average the mapped 0–100 scores from step 4. One vote per outlet. Do not average raw scores, and do not average the $Z$ values first.",
        r"$$
\mathrm{Score}_i = \frac{\mathrm{Score}_{i,1} + \mathrm{Score}_{i,2} + \cdots + \mathrm{Score}_{i,N}}{N}
$$
$$
\mathrm{Score}_i = \mathrm{mean}\!\left(\mathrm{map\_z}(Z_{i,1}),\;\ldots,\;\mathrm{map\_z}(Z_{i,N})\right)
$$",
        "def game_score(zs):\n    # Convert each outlet Z first, then average the 0-100 scores.\n    return sum(map_z(z) for z in zs) / len(zs)",
    ));

    body.push_str(&step(
        6,
        "Why this is fair",
        "Setup: the same game gets a raw $70$ from two outlets. A simple average treats both as identical, so the game score is $70$. That is wrong if one outlet usually scores near $90$ and the other usually scores near $40$. The $70$ from the generous outlet is a <em>bad</em> review for them. The $70$ from the harsh outlet is a <em>good</em> review for them.<br><br>Important: step 4 does <em>not</em> take the raw $70$ and nudge it up or down. It asks “how unusual was this for that outlet?” and places that unusualness around the catalog mean $\\mu_{\\mathrm{global}}$. In this example the catalog mean is $65$.",
        r"Both outlets give raw score $70$. After their histories are adjusted (step 2):
$$
\mu'_{\mathrm{lenient}} = 81.56,\quad \sigma'_{\mathrm{lenient}} = 9.88
$$
$$
\mu'_{\mathrm{harsh}} = 48.60,\quad \sigma'_{\mathrm{harsh}} = 10.73
$$
Deviation vs <em>that same outlet</em> (step 3):
$$
Z_{\mathrm{lenient}} = \frac{70 - 81.56}{9.88} = -1.17
\quad\text{(below their usual scores)}
$$
$$
Z_{\mathrm{harsh}} = \frac{70 - 48.60}{10.73} = 1.99
\quad\text{(above their usual scores)}
$$
Map each $Z$ around $\mu_{\mathrm{global}}=65$ (step 4)—not onto the raw $70$:
$$
\mathrm{Score}_{\mathrm{lenient}} = 65 + (-1.17)\cdot 10 = 53.30
$$
$$
\mathrm{Score}_{\mathrm{harsh}} = 65 + 1.99\cdot 10 = 84.90
$$
Then average (step 5):
$$
\mathrm{Score} = \frac{53.30 + 84.90}{2} = 69.10
$$
The generous outlet's soft $70$ maps to $53.30$ (below the catalog mean). The harsh outlet's strong $70$ maps to $84.90$ (above it). Relative to each other, harsh praise pulls the game <em>up</em> and soft praise pulls it <em>down</em>. Neither mapped value is “the raw $70$ adjusted.” The simple mean ($70$) cannot see that. The SourceCritic score ($69.10$) can.",
        "mu_global = 65  # catalog mean in this example\nz_lenient = (70 - 81.56) / 9.88  # -1.17\nz_harsh   = (70 - 48.60) / 10.73 #  1.99\n\nscore_lenient = map_z(z_lenient, mu_global)  # 53.30\nscore_harsh   = map_z(z_harsh, mu_global)    # 84.90\n\ngame_score([z_lenient, z_harsh], mu_global)  # 69.10",
    ));

    body.push_str("</div>");
    body
}

fn ok(section: Section, title: &str, body: &str) -> (StatusCode, Html<String>) {
    (StatusCode::OK, document(section, title, body, None, &Seo::default()))
}

fn internal(error: String) -> (StatusCode, Html<String>) {
    eprintln!("internal error: {error}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        document(
            Section::Other,
            "Error",
            "<h1 class=\"page\">Internal error.</h1>",
            None,
            &Seo::default(),
        ),
    )
}

struct Seo {
    description: String,
    image: Option<String>,
    json_ld: String,
    extra_head: String,
}

impl Default for Seo {
    fn default() -> Self {
        Self {
            description: String::new(),
            image: None,
            json_ld: String::new(),
            extra_head: String::new(),
        }
    }
}

fn ad_unit(class: &str, min_height: &str) -> String {
    let Some(client) = configured_id("adsense_client") else {
        return String::new();
    };
    format!(
        "<aside class=\"{class} ad-unit is-empty\" hidden data-ad-client=\"{client}\" aria-label=\"Advertisement\">\
           <span class=\"site-ad-label\">Advertisement</span>\
           <div class=\"site-ad-slot\">\
             <ins class=\"adsbygoogle\" style=\"display:block;min-height:{min_height}\" \
               data-ad-client=\"{client}\" data-ad-slot=\"8380670310\" \
               data-ad-format=\"rectangle\" data-full-width-responsive=\"false\"></ins>\
           </div>\
         </aside>",
        class = class,
        client = esc(&client),
        min_height = min_height,
    )
}

fn ad_slot_html() -> String {
    ad_unit("site-ad-rail", "600px").replace(
        "class=\"site-ad-rail ad-unit\"",
        "class=\"site-ad-rail ad-unit\" id=\"site-ad\"",
    )
}

fn document(section: Section, title: &str, body: &str, path: Option<&str>, seo: &Seo) -> Html<String> {
    let header = site_header(section, path);
    let katex = if matches!(section, Section::Score | Section::Outlets | Section::About) {
        r#"<link rel="stylesheet" href="https://cdn.jsdelivr.net/npm/katex@0.16.22/dist/katex.min.css" crossorigin="anonymous">
<script defer src="https://cdn.jsdelivr.net/npm/katex@0.16.22/dist/katex.min.js" crossorigin="anonymous"></script>
<script defer src="https://cdn.jsdelivr.net/npm/katex@0.16.22/dist/contrib/auto-render.min.js" crossorigin="anonymous"
  onload="renderMathInElement(document.body,{delimiters:[{left:'$$',right:'$$',display:true},{left:'$',right:'$',display:false}],throwOnError:false});"></script>"#
    } else {
        ""
    };
    let ad = ad_slot_html();
    let canonical = canonical_url(section, path);
    let full_title = if title.contains("SourceCritic") {
        title.to_string()
    } else {
        format!("{title} | SourceCritic")
    };
    let description = if seo.description.is_empty() {
        format!("{full_title}. Critic scores adjusted for each outlet's scoring habit.")
    } else {
        seo.description.clone()
    };
    let title_html = esc(title);
    let description_html = esc(&description);
    let image = seo
        .image
        .clone()
        .unwrap_or_else(|| format!("{SITE_URL}/og-default.png"));
    let json_ld = if seo.json_ld.is_empty() {
        String::new()
    } else {
        format!(
            "<script type=\"application/ld+json\">{}</script>",
            seo.json_ld
        )
    };
    let ga = configured_id("ga4_id").unwrap_or_default();
    let (gtm_boot, gtm_head, gtm_body) = match gtm_container_id() {
        Some(id) => (
            "gtag('js', new Date());dataLayer.push({'gtm.start':new Date().getTime(),event:'gtm.js'});"
                .to_string(),
            format!(
                "<script async src=\"https://www.googletagmanager.com/gtm.js?id={id}\"></script>"
            ),
            format!(
                "<noscript><iframe src=\"https://www.googletagmanager.com/ns.html?id={id}\" height=\"0\" width=\"0\" style=\"display:none;visibility:hidden\"></iframe></noscript>"
            ),
        ),
        None => (String::new(), String::new(), String::new()),
    };
    Html(format!(
        "<!DOCTYPE html>\
         <html lang=\"en\">\
         <head>\
           <meta charset=\"utf-8\">\
           <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
           <title>{title_html}</title>\
           <meta name=\"description\" content=\"{description_html}\">\
           <link rel=\"canonical\" href=\"{canonical}\">\
           <link rel=\"alternate\" type=\"application/rss+xml\" title=\"SourceCritic\" href=\"{SITE_URL}/feed.xml\">\
           <link rel=\"icon\" href=\"/favicon.ico?v=s2\" sizes=\"16x16 32x32 48x48\">\
           <link rel=\"icon\" href=\"/favicon-48.png?v=s2\" type=\"image/png\" sizes=\"48x48\">\
           <link rel=\"icon\" href=\"/icon-192.png?v=s2\" type=\"image/png\" sizes=\"192x192\">\
           <link rel=\"icon\" href=\"/favicon.svg?v=s2\" type=\"image/svg+xml\">\
           <link rel=\"apple-touch-icon\" href=\"/apple-touch-icon.png?v=s2\">\
           <link rel=\"manifest\" href=\"/site.webmanifest?v=s2\">\
           <meta name=\"theme-color\" content=\"#351F2B\">\
           <meta property=\"og:title\" content=\"{title_html}\">\
           <meta property=\"og:description\" content=\"{description_html}\">\
           <meta property=\"og:image\" content=\"{image}\">\
           <meta property=\"og:url\" content=\"{canonical}\">\
           <meta property=\"og:type\" content=\"website\">\
           <meta name=\"twitter:card\" content=\"summary_large_image\">\
           <meta name=\"twitter:title\" content=\"{title_html}\">\
           <meta name=\"twitter:description\" content=\"{description_html}\">\
           <meta name=\"twitter:image\" content=\"{image}\">\
           {json_ld}\
           {extra_head}\
           <script>\
             window.dataLayer=window.dataLayer||[];\
             function gtag(){{dataLayer.push(arguments);}}\
             gtag('consent','default',{{\
               ad_storage:'denied',ad_user_data:'denied',ad_personalization:'denied',\
               analytics_storage:'denied',wait_for_update:500\
             }});\
             (function(){{\
               try {{\
                 var raw=localStorage.getItem('sc_consent');\
                 if(!raw)return;\
                 var status=raw,when=NaN,pipe=raw.indexOf('|');\
                 if(pipe>=0){{status=raw.slice(0,pipe);when=Date.parse(raw.slice(pipe+1));}}\
                 else if(raw==='granted'||raw==='denied'||raw==='npa'){{\
                   status=raw==='npa'?'denied':raw;when=Date.now();\
                   localStorage.setItem('sc_consent',status+'|'+new Date().toISOString());\
                 }} else return;\
                 if(status!=='granted'&&status!=='denied')return;\
                 if(!isFinite(when)||Date.now()-when>365*24*60*60*1000)return;\
                 document.documentElement.classList.add('sc-consent-set');\
                 if(status==='granted')gtag('consent','update',{{\
                   ad_storage:'granted',ad_user_data:'granted',\
                   ad_personalization:'granted',analytics_storage:'granted'\
                 }});\
               }} catch(e){{}}\
             }})();\
             {gtm_boot}\
           </script>\
           {gtm_head}\
           <link rel=\"preconnect\" href=\"https://fonts.googleapis.com\">\
           <link rel=\"preconnect\" href=\"https://fonts.gstatic.com\" crossorigin>\
           <link href=\"https://fonts.googleapis.com/css2?family=IBM+Plex+Mono:wght@400;500;700&family=IBM+Plex+Sans:wght@400;500;600&family=IBM+Plex+Serif:wght@600&family=Libre+Bodoni:ital,wght@0,500;0,600;0,700;1,500;1,600&display=swap\" rel=\"stylesheet\">\
           {katex}\
           <style>{CSS}</style>\
           <script>{SITE_JS}</script>\
         </head>\
         <body data-ga=\"{ga}\">\
           {gtm_body}\
           {header}\
           <div class=\"page-shell\">\
             <main>\
               {body}\
             </main>\
             {ad}\
           </div>\
           {footer}\
           {cookie}\
           <noscript><style>.cookie-banner{{display:none!important}}</style></noscript>\
         </body>\
         </html>",
        title_html = title_html,
        description_html = description_html,
        canonical = esc(&canonical),
        image = esc(&image),
        json_ld = json_ld,
        extra_head = seo.extra_head,
        gtm_boot = gtm_boot,
        gtm_head = gtm_head,
        gtm_body = gtm_body,
        ga = esc(&ga),
        header = header,
        footer = site_footer(),
        cookie = cookie_banner(),
        ad = ad,
    ))
}

fn canonical_url(section: Section, path: Option<&str>) -> String {
    let raw = match path {
        Some(p) if p == "/" || p.is_empty() => "/".to_string(),
        Some(p) => p.to_string(),
        None => match section {
            Section::Games => "/".to_string(),
            Section::Outlets => "/outlets/".to_string(),
            Section::Score => "/score/".to_string(),
            Section::About => "/about/".to_string(),
            Section::Other => "/".to_string(),
        },
    };
    let with_slash = if raw == "/" || raw.ends_with('/') {
        raw
    } else {
        format!("{raw}/")
    };
    format!("{SITE_URL}{with_slash}")
}

/// Render every public HTML page for the static export.
/// Paths are relative (`index.html`, `game/{slug}/index.html`, …).
pub fn render_all_pages(db: &crate::db::Database) -> Result<Vec<(String, String)>, String> {
    let mut pages = Vec::new();

    eprintln!("render: list_games");
    let all_games = db.list_games().map_err(|e| e.to_string())?;
    let recent_reviews = db
        .recent_dated_reviews(RECENTLY_REVIEWED_CAP, RECENTLY_REVIEWED_PER_GAME)
        .map_err(|e| e.to_string())?;
    eprintln!("render: listed {} games", all_games.len());
    let mut games: Vec<GameView> = Vec::new();
    for game in &all_games {
        if let Some(reason) = withhold_page(game) {
            eprintln!("draft: {} - {reason}", game.title);
        } else {
            games.push(game.clone());
        }
    }
    publish_best_nav(&games);
    let platforms = collect_platforms(&games);
    let years = collect_years(&games);
    sort_games(&mut games, "score");
    let filters = GameFilters {
        platform: "all".into(),
        year: "all".into(),
        min_reviews: DEFAULT_MIN_REVIEWS,
    };
    let catalog_total = games.len();
    let filtered: Vec<GameView> = games
        .iter()
        .filter(|game| game_matches(game, &filters))
        .cloned()
        .collect();
    let filtered_total = filtered.len();
    let page_count = filtered_total.div_ceil(PAGE_SIZE).max(1);
    eprintln!("render: catalog pages {page_count}");
    for page in 1..=page_count {
        let start = (page - 1) * PAGE_SIZE;
        let end = (start + PAGE_SIZE).min(filtered_total);
        let slice = if filtered_total == 0 {
            &filtered[..]
        } else {
            &filtered[start..end]
        };
        let path = page_href(page);
        let file = if page == 1 {
            "index.html".to_string()
        } else {
            format!("page/{page}/index.html")
        };
        let description = format!(
            "Critic scores for {filtered_total} games, adjusted for each outlet's scoring habit. Page {page} of {page_count}."
        );
        pages.push((
            file,
            document(
                Section::Games,
                "SourceCritic: critic scores and reviews",
                &game_list(
                    slice,
                    "score",
                    &filters,
                    &platforms,
                    &years,
                    catalog_total,
                    filtered_total,
                    page,
                    page_count,
                    Some(&all_games),
                    Some(&recent_reviews),
                ),
                Some(&path),
                &Seo {
                    description,
                    image: Some(format!("{SITE_URL}/og-default.png")),
                    json_ld: item_list_json("SourceCritic games", slice),
                    extra_head: pager_head(page, page_count),
                },
            )
            .0,
        ));
    }

    eprintln!("render: best_catalog");
    let catalog = best_catalog(&games);
    eprintln!("render: published_slugs");
    let slugs = published_slugs(&all_games);
    let ctx = PageCtx {
        games: &games,
        catalog: &catalog,
        slugs: &slugs,
    };
    eprintln!("render: {} game pages", all_games.len());
    for game in &all_games {
        let mut detailed = db
            .get_game(&game.slug)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("missing game {}", game.slug))?;
        sort_game_reviews(&mut detailed.reviews, "name", detailed.mu_global);
        let slug = published_slug(&detailed, &ctx);
        let path = format!("/game/{slug}/");
        let scored = detailed
            .reviews
            .iter()
            .filter(|review| counts_for_score(review))
            .count();
        let title_score = if under_review_floor(&detailed) {
            None
        } else {
            adjusted_score(&detailed)
        };
        pages.push((
            format!("game/{slug}/index.html"),
            document(
                Section::Other,
                &super::consensus::game_document_title(&detailed.title, title_score, scored),
                &game_page(&detailed, "name", &ctx),
                Some(&path),
                &game_seo(&detailed, &slug),
            )
            .0,
        ));
        if slug != detailed.slug {
            pages.push((
                format!("game/{}/index.html", detailed.slug),
                redirect_page(&path),
            ));
        }
    }
    pages.push((
        "game/baldur-s-gate-3/index.html".into(),
        redirect_page("/game/baldurs-gate-3/"),
    ));
    for (from_slug, to_slug) in catalog_game_redirects() {
        if from_slug == to_slug {
            continue;
        }
        if all_games.iter().any(|game| game.slug == from_slug) {
            continue;
        }
        pages.push((
            format!("game/{from_slug}/index.html"),
            redirect_page(&format!("/game/{to_slug}/")),
        ));
    }

    eprintln!("render: outlets");
    let mut outlets = db.list_outlets().map_err(|e| e.to_string())?;
    outlets.retain(|outlet| is_public_outlet(&outlet.slug));
    sort_outlets(&mut outlets, "reviews");
    pages.push((
        "outlets/index.html".into(),
        document(
            Section::Outlets,
            "Outlets | SourceCritic",
            &outlet_list(&outlets, "reviews"),
            Some("/outlets/"),
            &Seo {
                description: format!(
                    "{} and the scoring habit behind each SourceCritic score.",
                    count_label(outlets.len(), "critic outlet", "critic outlets"),
                ),
                ..Seo::default()
            },
        )
        .0,
    ));

    for outlet in &outlets {
        let mut detailed = db
            .get_outlet(&outlet.slug)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("missing outlet {}", outlet.slug))?;
        sort_outlet_reviews(&mut detailed.reviews, "name", detailed.mu_global);
        let path = format!("/outlet/{}/", detailed.slug);
        pages.push((
            format!("outlet/{}/index.html", detailed.slug),
            document(
                Section::Outlets,
                &format!("{} reviews | SourceCritic", detailed.name),
                &outlet_page(&detailed, "name", &slugs),
                Some(&path),
                &Seo {
                    description: format!(
                        "{} has {} in SourceCritic. Raw mean {}, shrunk mean {}.",
                        detailed.name,
                        count_label(detailed.n as usize, "review", "reviews"),
                        fmt_num(detailed.mu),
                        fmt_num(detailed.mu_prime)
                    ),
                    ..Seo::default()
                },
            )
            .0,
        ));
    }

    pages.push((
        "score/index.html".into(),
        document(
            Section::Score,
            "How the SourceCritic score is calculated",
            &method_page(),
            Some("/score/"),
            &Seo {
                description: "How SourceCritic turns each outlet's habit into a 0–100 score: normalize, z-score, map, then average.".into(),
                ..Seo::default()
            },
        )
        .0,
    ));
    pages.push((
        "about/index.html".into(),
        document(
            Section::About,
            "About SourceCritic: methodology and sources",
            &about_page(),
            Some("/about/"),
            &Seo {
                description: "Where SourceCritic scores come from, how reviews are collected, and how to get in touch.".into(),
                ..Seo::default()
            },
        )
        .0,
    ));
    pages.push((
        "privacy/index.html".into(),
        document(
            Section::Other,
            "Privacy policy | SourceCritic",
            &legal_page(true),
            Some("/privacy/"),
            &Seo {
                description: "What SourceCritic collects, how AdSense and Analytics cookies work, and your LGPD rights.".into(),
                ..Seo::default()
            },
        )
        .0,
    ));
    pages.push((
        "terms/index.html".into(),
        document(
            Section::Other,
            "Terms of use | SourceCritic",
            &legal_page(false),
            Some("/terms/"),
            &Seo {
                description: "Terms for using SourceCritic. Reviews belong to the outlets that published them.".into(),
                ..Seo::default()
            },
        )
        .0,
    ));
    pages.push((
        "account/index.html".into(),
        document(
            Section::Other,
            "Account | SourceCritic",
            &account_page(),
            Some("/account/"),
            &account_seo(),
        )
        .0,
    ));
        eprintln!("render: discovery");
pages.extend(discovery_pages(&games, &outlets));
        eprintln!("render: releases");
pages.extend(release_pages(&all_games));
    pages.push((
        "404.html".into(),
        document(
            Section::Other,
            "Not found",
            "<h1 class=\"page\">Page not found.</h1><p class=\"lead\"><a href=\"/\">Back to games</a></p>",
            Some("/"),
            &Seo::default(),
        )
        .0,
    ));

    eprintln!("render: done {} pages", pages.len());
    Ok(pages)
}

pub fn games_index_json(games: &[GameView]) -> String {
    let mut items = Vec::new();
    for game in games {
        let mut platforms = Vec::new();
        for platform in &game.platforms {
            let key = platform_key(platform);
            if !key.is_empty() && !platforms.iter().any(|existing: &String| existing == &key) {
                platforms.push(key);
            }
        }
        let labels = platforms
            .iter()
            .map(|key| platform_label(key))
            .collect::<Vec<_>>()
            .join(", ");
        let cover = game.cover_path.as_deref().and_then(|path| {
            if !path.starts_with("/covers/") || path.contains("..") {
                return None;
            }
            let stem = path
                .rsplit('/')
                .next()
                .and_then(|file| file.rsplit_once('.').map(|(name, _)| name))?;
            let webp = format!("/covers/{stem}-112.webp");
            if static_cover_exists(&webp) {
                Some(webp)
            } else if static_cover_exists(path) {
                Some(path.to_string())
            } else {
                None
            }
        });
        if withhold_page(game).is_some() {
            continue;
        }
        items.push(serde_json::json!({
            "slug": public_slug(&game.slug, &game.title),
            "title": game.title,
            "score": adjusted_score(game),
            "mean": game.simple_mean.filter(|value| value.is_finite()),
            "reviews": game.review_count,
            "year": game.release_year,
            "released": game.released_on,
            "platforms": platforms,
            "platform_labels": labels,
            "cover": cover,
            "provisional": game.review_count > 0 && game.review_count < 10,
            "early": false,
        }));
    }
    serde_json::to_string(&items).unwrap_or_else(|_| "[]".into())
}


/// Decodes HTML character references once (`&quot;` -> `"`, `&#8220;` -> `“`).
/// Synopses are stored with entities still encoded; esc() then runs on the decoded text.
/// Unknown names are left as written. The database repair decodes until stable.
fn decode_entities(raw: &str) -> String {
    if !raw.contains('&') {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        let decoded = tail.find(';').filter(|end| *end <= 12).and_then(|end| {
            named_or_numeric_entity(&tail[1..end]).map(|ch| (ch, end + 1))
        });
        match decoded {
            Some((ch, consumed)) => {
                out.push(ch);
                rest = &tail[consumed..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn named_or_numeric_entity(name: &str) -> Option<char> {
    if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => number.parse::<u32>().ok()?,
        };
        return char::from_u32(code);
    }
    Some(match name {
        "amp" => '&',
        "quot" => '"',
        "apos" => '\'',
        "lt" => '<',
        "gt" => '>',
        "nbsp" => '\u{a0}',
        "ndash" => '\u{2013}',
        "mdash" => '\u{2014}',
        "hellip" => '\u{2026}',
        "lsquo" => '\u{2018}',
        "rsquo" => '\u{2019}',
        "ldquo" => '\u{201c}',
        "rdquo" => '\u{201d}',
        _ => return None,
    })
}

fn esc(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

fn is_public_outlet(slug: &str) -> bool {
    !matches!(slug, "metacritic-users" | "opencritic-recommend")
}

/// A review counts only with a finite score and a stamped verifiable link.
/// `verifiable` already requires an article/archive URL and content_ok.
fn counts_for_score(review: &crate::db::ReviewView) -> bool {
    is_public_outlet(&review.outlet_slug)
        && review.outlet_slug != "kotaku"
        && review.raw_score.is_some_and(|score| score.is_finite())
        && review.verifiable
}

/// Published adjusted score, or `None` when it was never computed / is not finite.
fn adjusted_score(game: &GameView) -> Option<f64> {
    game.agg_score.filter(|score| score.is_finite())
}

fn scored_norms(game: &GameView) -> Vec<f64> {
    game.reviews
        .iter()
        .filter(|review| counts_for_score(review))
        .map(|review| review.raw_score_norm)
        .collect()
}

fn clip_excerpt(text: &str) -> String {
    let raw = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if raw.is_empty() {
        return String::new();
    }
    let mut kept: Vec<&str> = Vec::new();
    for sentence in raw.split_inclusive(['.', '!', '?']) {
        let sentence = sentence.trim();
        if sentence.is_empty() {
            continue;
        }
        if kept.len() >= 2 {
            break;
        }
        let candidate = if kept.is_empty() {
            sentence.to_string()
        } else {
            format!("{} {}", kept.join(" "), sentence)
        };
        if candidate.chars().count() > 300 && !kept.is_empty() {
            break;
        }
        kept.push(sentence);
        if candidate.chars().count() >= 300 {
            break;
        }
    }
    let mut out = kept.join(" ");
    if out.chars().count() > 300 {
        let window: String = out.chars().take(300).collect();
        if let Some(end) = window.rfind(['.', '!', '?']) {
            out = window[..=end].trim().to_string();
        } else if let Some(end) = window.rfind(' ') {
            out = window[..end].trim().to_string();
        } else {
            out = window;
        }
    }
    if out != raw && !out.ends_with('…') {
        out = out.trim_end_matches(['.', '!', '?', ' ']).to_string();
        out.push('…');
    }
    out
}

pub(crate) fn refresh_target(html: &str) -> Option<String> {
    let marker = "http-equiv=\"refresh\" content=\"0; url=";
    let rest = html.split(marker).nth(1)?;
    let target = rest.split('"').next()?;
    if target.starts_with('/') {
        Some(target.replace("&amp;", "&"))
    } else {
        None
    }
}

/// Slug redirects from `data/catalog_games.json` (`status: merged_into`).
fn catalog_game_redirects() -> Vec<(String, String)> {
    let Ok(raw) = std::fs::read_to_string("data/catalog_games.json") else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Vec::new();
    };
    let Some(games) = value.get("games").and_then(|item| item.as_object()) else {
        return Vec::new();
    };
    let mut redirects = Vec::new();
    for (slug, entry) in games {
        let status = entry.get("status").and_then(|item| item.as_str());
        let target = entry
            .get("merged_into")
            .and_then(|item| item.as_str())
            .unwrap_or("");
        if status == Some("merged_into") && !target.is_empty() && target != slug {
            redirects.push((slug.clone(), target.to_string()));
        }
    }
    redirects
}

fn redirect_page(target: &str) -> String {
    format!(
        "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <link rel=\"canonical\" href=\"{origin}{target}\">\
         <meta name=\"robots\" content=\"noindex\">\
         <meta http-equiv=\"refresh\" content=\"0; url={target}\">\
         <title>Redirect</title></head><body>\
         <p><a href=\"{target}\">Continue</a></p></body></html>",
        origin = SITE_URL,
        target = esc(target),
    )
}

fn game_seo(game: &GameView, slug: &str) -> Seo {
    let scored_reviews: Vec<&ReviewView> = game
        .reviews
        .iter()
        .filter(|review| counts_for_score(review))
        .collect();
    let score = if scored_reviews.is_empty() {
        None
    } else {
        adjusted_score(game)
    };
    let platforms: Vec<String> = game
        .platforms
        .iter()
        .map(|platform| platform_label(&platform_key(platform)))
        .collect();
    let description = super::consensus::game_meta_description(
        &game.title,
        game.release_year,
        &platforms,
        score,
        scored_reviews.len(),
        &scored_reviews,
    );
    let image = Some(format!("{SITE_URL}/og/{slug}.jpg"));
    let mut extra_head = String::new();
    if under_review_floor(game) {
        extra_head = "<meta name=\"robots\" content=\"noindex\">".to_string();
    }
    extra_head.push_str(&user_reviews_script_tag());
    Seo {
        description,
        image,
        json_ld: game_json_ld(game, slug),
        extra_head,
    }
}

fn game_json_ld(game: &GameView, slug: &str) -> String {
    let mut reviews = Vec::new();
    let scored: Vec<_> = game
        .reviews
        .iter()
        .filter(|review| counts_for_score(review))
        .collect();
    for review in &scored {
        let url = review
            .review_url
            .as_deref()
            .filter(|url| url.starts_with("http://") || url.starts_with("https://"));
        let rating = fmt_score(review.raw_score_norm);
        let mut item = serde_json::json!({
            "@type": "Review",
            "author": {"@type": "Organization", "name": review.outlet_name},
            "reviewRating": {
                "@type": "Rating",
                "ratingValue": rating,
                "bestRating": "100",
                "worstRating": "0"
            }
        });
        if let Some(url) = url {
            item["url"] = serde_json::Value::String(url.to_string());
        }
        reviews.push(item);
    }
    let mut value = serde_json::json!({
        "@context": "https://schema.org",
        "@type": "VideoGame",
        "name": game.title,
        "url": format!("{SITE_URL}/game/{slug}/"),
        "description": decode_entities(&game.synopsis.clone().unwrap_or_default()),
        "gamePlatform": game.platforms.iter().map(|platform| platform_label(&platform_key(platform))).collect::<Vec<_>>(),
        "review": reviews,
    });
    if !game.aliases.is_empty() {
        value["alternateName"] = serde_json::json!(game.aliases);
    }
    if let Some(day) = game
        .released_on
        .as_deref()
        .filter(|value| ordinal_date(value).is_some())
    {
        value["datePublished"] = serde_json::Value::String(day.to_string());
    } else if let Some(year) = game.release_year {
        value["datePublished"] = serde_json::Value::String(year.to_string());
    }
    if !under_review_floor(game) {
        if let Some(score) = adjusted_score(game) {
            if !scored.is_empty() {
                value["aggregateRating"] = serde_json::json!({
                    "@type": "AggregateRating",
                    "ratingValue": fmt_score(score),
                    "bestRating": "100",
                    "worstRating": "0",
                    "ratingCount": scored.len()
                });
            }
        }
    }
    serde_json::to_string(&value).unwrap_or_else(|_| "{}".into())
}

fn fmt_score(value: f64) -> String {
    format!("{}", value.round() as i64)
}

/// Scale the outlet actually publishes on. Aggregator rows were stored as 0–100.
fn native_scale(slug: &str) -> Option<f64> {
    if slug == "ign" || slug.starts_with("ign-") {
        return Some(10.0);
    }
    if slug == "eurogamer" || slug.starts_with("eurogamer-") {
        return Some(5.0);
    }
    if slug == "gamespot" || slug.starts_with("gamespot-") {
        return Some(10.0);
    }
    Some(match slug {
        "gamesradar" | "vg247" | "guardian" | "giant-bomb" | "easy-allies" | "usgamer"
        | "telegraph" | "gamepro" | "australian-gamepro" => 5.0,
        "jeuxvideo-com" => 20.0,
        "weekly-famitsu" => 40.0,
        "edge-magazine" | "game-informer" | "egm" | "metro-gamecentral" | "thesixthaxis"
        | "worth-playing" | "cogconnected" | "gamingtrend" | "hardcore-gamer" | "shacknews"
        | "dualshockers" | "god-is-a-geek" | "gamingbolt" | "game-revolution"
        | "nintendoworldreport" | "playstation-lifestyle" | "videogamer" | "ztgd"
        | "gaming-nexus" | "noobfeed" | "gamespew" | "techraptor" | "monstervine"
        | "noisy-pixel" | "checkpoint-gaming" | "impulsegamer" | "digital-chumps"
        | "gaming-age" | "cubed3" | "playstation-universe" | "video-chums" | "atomix"
        | "areajugones" | "meristation" | "vandal" | "3djuegos"
        | "multiplayer-it" | "everyeye-it" | "spaziogames" | "gamer-nl" | "xgn"
        | "the-games-machine" | "gameblast" | "psx-brasil" | "levelup" | "pure-xbox"
        | "rpg-site" | "attack-of-the-fanboy" | "stevivor" | "vgc" | "polygon" | "destructoid"
        | "nintendo-life" | "push-square" | "gamekult" => 10.0,
        _ => return None,
    })
}

fn format_on_scale(value: f64, scale: f64) -> String {
    let number = if scale >= 100.0 {
        format!("{}", value.round() as i64)
    } else {
        let rounded = (value * 10.0).round() / 10.0;
        if (rounded - rounded.round()).abs() < 0.001 {
            format!("{}", rounded.round() as i64)
        } else {
            format!("{rounded:.1}")
        }
    };
    let ceiling = if (scale - scale.round()).abs() < 0.001 {
        format!("{}", scale.round() as i64)
    } else {
        format!("{scale}")
    };
    format!("{number}/{ceiling}")
}

/// `9/10` or `4/5` when the outlet's scale is known. A row already stored on
/// that scale is left as written. A flattened aggregator `90/100` is converted.
fn presented_raw(slug: &str, raw: Option<f64>, scale: Option<f64>, norm: f64) -> String {
    if let (Some(raw), Some(scale)) = (raw, scale) {
        let flattened = scale >= 99.5 && (raw - norm).abs() < 0.051;
        if !flattened {
            return format_on_scale(raw, scale);
        }
    }
    if let Some(scale) = native_scale(slug) {
        if scale < 99.5 {
            return format_on_scale(norm * scale / 100.0, scale);
        }
    }
    format_on_scale(raw.unwrap_or(norm), scale.unwrap_or(100.0))
}

fn fmt_z(value: f64) -> String {
    format!("{:.2}", value)
}

fn fold_accents(value: &str) -> String {
    value
        .chars()
        .map(|ch| match ch {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            other => other,
        })
        .collect()
}

fn slugify_title(title: &str) -> String {
    let mut cleaned = String::new();
    for ch in title.chars() {
        if matches!(ch, '\'' | '’' | 'ʼ' | '`') {
            continue;
        }
        cleaned.push(ch);
    }
    let folded = fold_accents(&cleaned.to_lowercase());
    let mut slug = String::new();
    let mut dash = false;
    for ch in folded.chars() {
        if ch.is_ascii_alphanumeric() {
            if dash && !slug.is_empty() {
                slug.push('-');
            }
            dash = false;
            slug.push(ch);
        } else {
            dash = true;
        }
    }
    slug
}

/// Apostrophes are deleted before hyphenating (`baldurs-gate-3`, `blueys-happy-snaps`).
/// Existing slugs change only when that rule reproduces the title slug.
fn public_slug(slug: &str, title: &str) -> String {
    let from_title = slugify_title(title);
    let collapsed = slug.replace("-s-", "s-");
    if from_title == collapsed && collapsed != slug {
        collapsed
    } else {
        slug.to_string()
    }
}

fn fmt_num(value: f64) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    format!("{rounded:.1}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}

/// Decision: the resting figure is the rounded integer. Hover and keyboard
/// focus reveal two decimal places. Used for the list headline, the list
/// subtitle, the game-page score and simple mean, and each review's score.
fn score_parts(value: f64) -> (String, String, String) {
    let rounded = (value * 100.0).round() / 100.0;
    let text = format!("{rounded:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.').to_string();
    match text.split_once('.') {
        Some((whole, frac)) => (whole.to_string(), format!(".{frac}"), text),
        None => (text.clone(), String::new(), text),
    }
}

fn score_figure(value: f64, class: &str, attrs: &str) -> String {
    let (whole, frac, title) = score_parts(value);
    let inner = if frac.is_empty() {
        format!("<span class=\"whole\">{whole}</span>", whole = esc(&whole))
    } else {
        format!(
            "<span class=\"whole\">{whole}</span><span class=\"frac\">{frac}</span>",
            whole = esc(&whole),
            frac = esc(&frac),
        )
    };
    let attrs = if attrs.is_empty() {
        String::new()
    } else {
        format!(" {attrs}")
    };
    format!(
        "<span class=\"{class}\"{attrs} title=\"{title}\">{inner}</span>",
        title = esc(&title),
    )
}

fn colored_figure(value: f64, score: f64, mean: f64) -> String {
    let figure = score_figure(value, "score-compact score-meta-num", "");
    if !score.is_finite() || !mean.is_finite() || (score - mean).abs() < f64::EPSILON {
        return figure;
    }
    let class = if score > mean { "cmp-low" } else { "cmp-high" };
    format!("<span class=\"{class}\">{figure}</span>")
}

/// Metacritic descriptions often end with leftover tags like `[Nintendo]` or `[GTA VI]`.
fn clean_synopsis(raw: &str) -> String {
    let mut text = raw.trim().to_string();
    loop {
        let trimmed = text.trim_end();
        let Some(close) = trimmed.rfind(']') else {
            text = trimmed.to_string();
            break;
        };
        let Some(open) = trimmed[..close].rfind('[') else {
            text = trimmed.to_string();
            break;
        };
        if close + 1 != trimmed.len() {
            text = trimmed.to_string();
            break;
        }
        let tag = &trimmed[open + 1..close];
        if tag.is_empty() || tag.chars().any(|ch| ch == '[' || ch == ']') {
            text = trimmed.to_string();
            break;
        }
        text = trimmed[..open].trim_end().to_string();
    }
    text
}

#[cfg(test)]
fn slugify(value: &str) -> String {
    let mut slug = String::new();
    let mut dash = false;
    for ch in value.chars().flat_map(|ch| ch.to_lowercase()) {
        let ch = match ch {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            other => other,
        };
        if ch.is_ascii_alphanumeric() {
            if dash && !slug.is_empty() {
                slug.push('-');
            }
            dash = false;
            slug.push(ch);
        } else {
            dash = true;
        }
    }
    slug
}

fn legal_page(privacy: bool) -> String {
    if privacy {
        String::from(
            "<h1 class=\"page\">Privacy policy</h1>\
             <p class=\"lead\">SourceCritic is a static site. This notice covers the LGPD (Brazil) and the GDPR (EEA, UK, and Switzerland).</p>\
             <p>We collect the least we can. The pages themselves do not ask for an account. If you subscribe to the newsletter, the email address goes to the provider named in the form (Buttondown, MailerLite, or Beehiiv) and is used only to send the weekly releases and scores. If you email us, we keep that message to reply.</p>\
             <p>Google Tag Manager loads on each page. Advertising (Google AdSense) and measurement (Google Analytics) stay off until you choose. A cookie banner offers Accept or Reject. Consent Mode v2 defaults to denied for ad_storage, ad_user_data, ad_personalization, and analytics_storage. Accepting grants those signals for analytics and ads. Rejecting keeps every type denied. Your choice is stored in localStorage for up to 12 months and can be changed with Cookie settings in the footer.</p>\
             <p>Purpose: show critic scores, fund hosting with ads, and understand which pages are used. Legal bases: consent for cookies, and legitimate interest for the publishing of publicly available review scores.</p>\
             <p>You can ask for access, correction, deletion, or portability of personal data we hold, and you can withdraw cookie consent with Cookie settings or by clearing site data. Contact <a href=\"mailto:joeltondbrandao@freedxm.com\">joeltondbrandao@freedxm.com</a>.</p>\
             <p>Reviews belong to the outlets that wrote them. SourceCritic shows the score, a short excerpt of one or two sentences, and a link to the original. We do not republish the full text.</p>"
        )
    } else {
        String::from(
            "<h1 class=\"page\">Terms of use</h1>\
             <p class=\"lead\">Using SourceCritic means you accept these terms.</p>\
             <p>Scores are an editorial transformation of published critic reviews. They are not an official score from any outlet, Metacritic, or OpenCritic. The method is described on <a href=\"/score/\">how the score works</a> and <a href=\"/about/\">about</a>.</p>\
             <p>Review text, scores, and names belong to the outlets. We display the score, a short excerpt, and a link. Do not treat an excerpt as the full review. Where to buy buttons may earn a commission at no extra cost to you; prices are not shown until a store feed is connected.</p>\
             <p>The site is provided as is. We do not promise that every score, platform, or year is complete. For privacy requests, use the address on <a href=\"/privacy/\">privacy</a>.</p>"
        )
    }
}

fn buy_block(title: &str, platforms: &[String]) -> String {
    let value = site_config();
    let Some(stores) = value.get("stores").and_then(|item| item.as_array()) else {
        return String::new();
    };
    let has_pc = platforms.iter().any(|platform| platform_key(platform) == "pc");
    let has_console = platforms
        .iter()
        .any(|platform| {
            let key = platform_key(platform);
            !key.is_empty() && key != "pc"
        });
    if !has_pc && !has_console {
        return String::new();
    }
    let query = urlencoding_min(title);
    let mut buttons = String::new();
    for store in stores {
        let kinds: Vec<&str> = store
            .get("kinds")
            .and_then(|item| item.as_array())
            .map(|items| items.iter().filter_map(|item| item.as_str()).collect())
            .unwrap_or_default();
        let fits = (has_pc && kinds.contains(&"pc")) || (has_console && kinds.contains(&"console"));
        if !fits {
            continue;
        }
        let id_key = store.get("id_key").and_then(|item| item.as_str()).unwrap_or("");
        let id = configured_id(id_key);
        let name = store.get("name").and_then(|item| item.as_str()).unwrap_or("Store");
        let template = store.get("url").and_then(|item| item.as_str()).unwrap_or("");
        if template.is_empty() || template.contains("YOUR_") {
            continue;
        }
        let url = store_url(template, &query, id.as_deref());
        if url.contains("YOUR_") || url.contains("{id}") {
            continue;
        }
        buttons.push_str(&format!(
            "<a href=\"{url}\" rel=\"sponsored nofollow noopener\" target=\"_blank\">{name}<small data-price-brl></small></a>",
            url = esc(&url),
            name = esc(name),
        ));
    }
    if buttons.is_empty() {
        return String::new();
    }
    format!(
        "<section class=\"buy-block\"><h2>Where to buy</h2>\
         <div class=\"buy-actions\">{buttons}</div>\
         <p class=\"buy-note\">Affiliate links: we may earn a commission at no cost to you.</p></section>"
    )
}

/// Search URL for a store. A placeholder affiliate id is left off the link.
fn store_url(template: &str, query: &str, id: Option<&str>) -> String {
    let (base, query_string) = template.split_once('?').unwrap_or((template, ""));
    let mut params = Vec::new();
    if !query_string.is_empty() {
        for part in query_string.split('&') {
            let (key, value) = part.split_once('=').unwrap_or((part, ""));
            if value.contains("{id}") {
                if let Some(id) = id {
                    params.push(format!("{key}={id}"));
                }
                continue;
            }
            params.push(part.replace("{query}", query));
        }
    }
    let path = base.replace("{query}", query);
    if params.is_empty() {
        path
    } else {
        format!("{path}?{}", params.join("&"))
    }
}

fn urlencoding_min(value: &str) -> String {
    let mut out = String::new();
    for byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => out.push(*byte as char),
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

fn population_std(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    let var = values.iter().map(|value| {
        let delta = value - mean;
        delta * delta
    }).sum::<f64>() / values.len() as f64;
    var.sqrt()
}

fn platform_launch_year(key: &str) -> i32 {
    match key {
        "ps5" | "xbox-series" => 2020,
        "ps4" | "xbox-one" => 2013,
        "switch" => 2017,
        "switch-2" => 2025,
        "ps3" | "xbox-360" | "wii" => 2006,
        "wii-u" | "vita" => 2012,
        "3ds" => 2011,
        "ds" | "psp" => 2004,
        "gamecube" | "xbox" => 2001,
        "n64" => 1996,
        "ps2" => 2000,
        "ps1" => 1994,
        "ios" => 2008,
        _ => 0,
    }
}

/// A game belongs on /best/{platform}/{year}/ only when it launched there that year.
fn released_on(game: &GameView, platform: &str, year: i32) -> bool {
    if !game.platform_years.is_empty() {
        return game
            .platform_years
            .iter()
            .any(|(key, released)| key == platform && *released == year);
    }
    game.release_year == Some(year)
        && year >= platform_launch_year(platform)
        && game
            .platforms
            .iter()
            .any(|item| platform_key(item) == platform)
}

fn habit_row(outlet: &crate::db::OutletView) -> String {
    let reviews = count_label(outlet.n as usize, "review", "reviews");
    format!(
        "<a class=\"row\" href=\"/outlet/{slug}/\"><span><strong>{name}</strong><small>{reviews} · μ′ {mu}</small></span><span class=\"score\">{mu}</span></a>",
        slug = esc(&outlet.slug),
        name = esc(&outlet.name),
        reviews = reviews,
        mu = fmt_num(outlet.mu_prime),
    )
}

fn release_score_and_status(game: &GameView) -> (String, String) {
    if game.review_count < 1 {
        return (
            "<span class=\"score score-compact score-pending\" aria-hidden=\"true\">—</span>"
                .to_string(),
            "<span class=\"release-label\">No score yet</span>".to_string(),
        );
    }
    if let Some(score) = adjusted_score(game) {
        let status = if game.review_count > 0 && game.review_count < 10 {
            "<span class=\"provisional\">provisional score</span>".to_string()
        } else {
            String::new()
        };
        (
            score_figure(score, "score score-compact", ""),
            status,
        )
    } else {
        (
            "<span class=\"score score-compact score-pending\" aria-hidden=\"true\">—</span>"
                .to_string(),
            "<span class=\"release-label\">No score yet</span>".to_string(),
        )
    }
}

#[cfg(test)]
fn release_score_cell(game: &GameView) -> String {
    let (score, status) = release_score_and_status(game);
    format!("{score}{status}")
}

fn release_out_row(game: &GameView) -> String {
    let slug = public_slug(&game.slug, &game.title);
    let platforms = game
        .platforms
        .iter()
        .map(|platform| platform_label(&platform_key(platform)))
        .collect::<Vec<_>>()
        .join(", ");
    let date = game
        .released_on
        .as_deref()
        .map(format_release_day)
        .unwrap_or_default();
    let cover = cover_img(game.cover_path.as_deref(), false, &game.title);
    let date_line = if platforms.is_empty() {
        date
    } else {
        format!("{date} · {platforms}")
    };
    let (score, status) = release_score_and_status(game);
    format!(
        "<a class=\"release-row\" href=\"/game/{slug}/\">\
           {cover}\
           <span class=\"release-info\"><strong>{title}</strong><small>{date_line}</small></span>\
           <span class=\"release-score\">{score}</span>\
           <span class=\"release-status\">{status}</span>\
         </a>",
        slug = esc(&slug),
        title = esc(&game.title),
        date_line = esc(&date_line),
        cover = cover,
        score = score,
        status = status,
    )
}

fn release_coming_row(game: &GameView) -> String {
    let slug = public_slug(&game.slug, &game.title);
    let platforms = game
        .platforms
        .iter()
        .map(|platform| platform_label(&platform_key(platform)))
        .collect::<Vec<_>>()
        .join(", ");
    let date = game
        .released_on
        .as_deref()
        .map(format_release_day)
        .unwrap_or_default();
    let detail = if platforms.is_empty() {
        date
    } else {
        format!("{date} · {platforms}")
    };
    format!(
        "<a class=\"release-row\" href=\"/game/{slug}/\">\
           <span class=\"meta\"><span><strong>{title}</strong><small>{detail}</small></span></span>\
         </a>",
        slug = esc(&slug),
        title = esc(&game.title),
        detail = esc(&detail),
    )
}

/// `(N, M)` popularity bar for `/releases/` and the home week carousel.
/// A game with no verifiable outlet review is listed when IGDB hypes ≥ N, or
/// when it is on PS5, Xbox Series X/S, Switch 2, or Switch and hypes ≥ M.
/// Tuned so a normal week lands around 15–40 games.
const RELEASE_HYPE_BAR: (i64, i64) = (5, 2);

/// Coming soon is the next four weeks, then stops.
const RELEASE_COMING_CAP: usize = 60;

const RELEASE_MAJOR_PLATFORMS: &[&str] = &["ps5", "xbox-series", "switch", "switch-2"];

fn release_title_is_junk(title: &str) -> bool {
    let trimmed = title.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("null") {
        return true;
    }
    // Title stand-in for IGDB types other than main game, remake, remaster,
    // and expanded game: bundle, pack, soundtrack, demo, DLC, expansion, season pass.
    let mut previous = String::new();
    for word in trimmed
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
    {
        let word = word.to_ascii_lowercase();
        if matches!(
            word.as_str(),
            "bundle"
                | "bundles"
                | "pack"
                | "packs"
                | "soundtrack"
                | "soundtracks"
                | "demo"
                | "demos"
                | "dlc"
                | "expansion"
                | "expansions"
        ) {
            return true;
        }
        if previous == "season" && (word == "pass" || word == "passes") {
            return true;
        }
        previous = word;
    }
    false
}

fn release_has_outlet_review(game: &GameView) -> bool {
    game.reviews.iter().any(|review| {
        review.verifiable && is_public_outlet(&review.outlet_slug)
    })
}

fn release_on_major_platform(game: &GameView) -> bool {
    game.platforms.iter().any(|platform| {
        let key = platform_key(platform);
        RELEASE_MAJOR_PLATFORMS.iter().any(|major| key == *major)
    })
}

fn release_passes_hype_bar(game: &GameView) -> bool {
    let (any_platform, major_platform) = RELEASE_HYPE_BAR;
    game.hypes >= any_platform
        || (release_on_major_platform(game) && game.hypes >= major_platform)
}

/// Junk is dropped first. What remains is listed with one verifiable outlet
/// review, or when it clears `RELEASE_HYPE_BAR`.
fn release_calendar_game(game: &GameView) -> bool {
    if release_title_is_junk(&game.title) {
        return false;
    }
    release_has_outlet_review(game) || release_passes_hype_bar(game)
}

fn release_date(game: &GameView) -> Option<i64> {
    // Original launch only. A later platform port is not a new release.
    game.released_on.as_deref().and_then(ordinal_date)
}

fn release_sort(a: &GameView, b: &GameView) -> std::cmp::Ordering {
    let da = release_date(a).unwrap_or(0);
    let db = release_date(b).unwrap_or(0);
    da.cmp(&db)
        .then_with(|| release_has_outlet_review(b).cmp(&release_has_outlet_review(a)))
        .then_with(|| b.hypes.cmp(&a.hypes))
        .then_with(|| a.title.cmp(&b.title))
}

fn release_week_sections<'a>(
    all_games: &'a [GameView],
    monday: i64,
    sunday: i64,
) -> (Vec<&'a GameView>, Vec<&'a GameView>) {
    let soon_end = sunday + 28;
    let mut out: Vec<&GameView> = all_games
        .iter()
        .filter(|game| {
            release_date(game).is_some_and(|day| (monday..=sunday).contains(&day))
                && release_calendar_game(game)
        })
        .collect();
    out.sort_by(|a, b| release_sort(a, b));
    let mut coming: Vec<&GameView> = all_games
        .iter()
        .filter(|game| {
            release_date(game).is_some_and(|day| day > sunday && day <= soon_end)
                && release_calendar_game(game)
        })
        .collect();
    coming.sort_by(|a, b| release_sort(a, b));
    coming.truncate(RELEASE_COMING_CAP);
    (out, coming)
}

/// How precisely a game without an exact day is announced (`/releases/`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum VagueWindow {
    Month,
    Season,
    Year,
    Unknown,
}

impl VagueWindow {
    const ALL: [VagueWindow; 4] = [
        VagueWindow::Month,
        VagueWindow::Season,
        VagueWindow::Year,
        VagueWindow::Unknown,
    ];

    fn heading(self) -> &'static str {
        match self {
            VagueWindow::Month => "Month announced",
            VagueWindow::Season => "Season announced",
            VagueWindow::Year => "Year announced",
            VagueWindow::Unknown => "No date announced",
        }
    }
}

const RELEASE_VAGUE_CAP: usize = 60;

/// Parses an announced window into its precision and the `(year, end month)` it ends in.
/// Accepts `Jan 2027`, `Q4 2026` (a season), `2028` and `2027-05`.
fn parse_release_window(text: &str) -> Option<(VagueWindow, i64, u32)> {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let text = text.trim();
    let parts: Vec<&str> = text.split(' ').collect();
    match parts.as_slice() {
        [first, year] => {
            let year: i64 = year.parse().ok()?;
            if let Some(quarter) = first.strip_prefix('Q').and_then(|n| n.parse::<u32>().ok()) {
                return (1..=4)
                    .contains(&quarter)
                    .then_some((VagueWindow::Season, year, quarter * 3));
            }
            let month = MONTHS.iter().position(|m| first.eq_ignore_ascii_case(m))?;
            Some((VagueWindow::Month, year, month as u32 + 1))
        }
        [only] => {
            if let Ok(year) = only.parse::<i64>() {
                return (only.len() == 4).then_some((VagueWindow::Year, year, 12));
            }
            let (year, month) = only.split_once('-')?;
            let year: i64 = year.parse().ok()?;
            let month: u32 = month.parse().ok()?;
            ((1..=12).contains(&month)).then_some((VagueWindow::Month, year, month))
        }
        _ => None,
    }
}

/// A game with no exact day and no verifiable review that is still ahead of today.
/// Games that already have a review but no day belong to the release-date backlog.
fn vague_window(game: &GameView, today: i64) -> Option<VagueWindow> {
    if game.released_on.is_some() || game.review_count > 0 || !release_calendar_game(game) {
        return None;
    }
    let approx = game
        .release_approx
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty());
    let Some(text) = approx else {
        return Some(VagueWindow::Unknown);
    };
    let (year, month, _) = civil_from_days(today);
    match parse_release_window(text) {
        Some((_, end_year, end_month)) if (end_year, end_month) < (year, month) => None,
        Some((window, _, _)) => Some(window),
        None => Some(VagueWindow::Unknown),
    }
}

fn release_vague_row(game: &GameView) -> String {
    let slug = public_slug(&game.slug, &game.title);
    let platforms = game
        .platforms
        .iter()
        .map(|platform| platform_label(&platform_key(platform)))
        .collect::<Vec<_>>()
        .join(", ");
    let window = game.release_approx.clone().unwrap_or_default();
    let detail = if platforms.is_empty() {
        window
    } else {
        format!("{window} · {platforms}")
    };
    format!(
        "<a class=\"release-row\" href=\"/game/{slug}/\">\
           <span class=\"meta\"><span><strong>{title}</strong><small>{detail}</small></span></span>\
         </a>",
        slug = esc(&slug),
        title = esc(&game.title),
        detail = esc(&detail),
    )
}

/// Per window precision: the total count and the most-hyped rows (capped).
fn release_vague_groups<'a>(
    all_games: &'a [GameView],
    today: i64,
) -> Vec<(VagueWindow, usize, Vec<&'a GameView>)> {
    VagueWindow::ALL
        .iter()
        .map(|window| {
            let mut games: Vec<&GameView> = all_games
                .iter()
                .filter(|game| vague_window(game, today) == Some(*window))
                .collect();
            games.sort_by(|a, b| b.hypes.cmp(&a.hypes).then_with(|| a.title.cmp(&b.title)));
            let total = games.len();
            games.truncate(RELEASE_VAGUE_CAP);
            (*window, total, games)
        })
        .collect()
}

fn release_vague_section(all_games: &[GameView], today: i64) -> String {
    let mut html = String::from("<section class=\"release-vague\"><h2>Coming soon, no exact day</h2>");
    for (window, total, games) in release_vague_groups(all_games, today) {
        html.push_str(&format!(
            "<h3>{heading} <small>({total})</small></h3>",
            heading = window.heading(),
        ));
        if games.is_empty() {
            html.push_str("<p class=\"muted\">None listed.</p>");
        }
        for game in &games {
            html.push_str(&release_vague_row(game));
        }
        if total > games.len() {
            html.push_str(&format!(
                "<p class=\"muted\">{} more not shown.</p>",
                total - games.len()
            ));
        }
    }
    html.push_str("</section>");
    html
}

fn release_intro(out: &[&GameView], coming: &[&GameView], range: &str) -> String {
    let mut best: Option<(&GameView, f64)> = None;
    for game in out {
        if game.review_count >= 1 {
            if let Some(score) = adjusted_score(game) {
                if best.map(|(_, value)| score > value).unwrap_or(true) {
                    best = Some((*game, score));
                }
            }
        }
    }
    let mut parts = vec![format!(
        "The week of {range} lists {} with a storefront release date in that window.",
        count_label(out.len(), "game", "games"),
    )];
    match best {
        Some((game, score)) => parts.push(format!(
            "Among titles with critic reviews so far, {title} leads with a SourceCritic score of {score}.",
            title = esc(&game.title),
            score = fmt_score(score),
        )),
        None if !out.is_empty() => {
            parts.push("No game in this window has a scored critic review yet.".into());
        }
        _ => {}
    }
    let coming_label = count_label(coming.len(), "game", "games");
    let (count_word, noun) = coming_label.split_once(' ').expect("count label");
    let coming_sentence = if coming.len() == 1 {
        format!(
            "{count_word} additional {noun} has a release date in the following four weeks and is listed under coming soon."
        )
    } else {
        format!(
            "{count_word} additional {noun} have release dates in the following four weeks and are listed under coming soon."
        )
    };
    parts.push(coming_sentence);
    parts.push(
        "Scores update as outlets publish reviews; the list only reflects games already in the SourceCritic catalog."
            .into(),
    );
    parts.join(" ")
}

fn release_week_href(year: i32, week: u32, current: (i32, u32)) -> String {
    if (year, week) == current {
        "/releases/".to_string()
    } else {
        format!("/releases/{}/", iso_week_stamp(year, week))
    }
}

fn release_week_nav(
    prev: Option<(i32, u32)>,
    next: Option<(i32, u32)>,
    current: (i32, u32),
) -> String {
    let prev_link = prev.map_or(String::new(), |(year, week)| {
        format!(
            "<a href=\"{}\">← Previous week</a>",
            esc(&release_week_href(year, week, current)),
        )
    });
    let next_link = next.map_or(String::new(), |(year, week)| {
        format!(
            "<a href=\"{}\">Next week →</a>",
            esc(&release_week_href(year, week, current)),
        )
    });
    if prev_link.is_empty() && next_link.is_empty() {
        String::new()
    } else {
        format!("<nav class=\"release-week-nav\">{prev_link}{next_link}</nav>")
    }
}

fn release_item_list_json(range: &str, games: &[&GameView]) -> String {
    item_list_json(&format!("New releases ({range})"), &games.iter().copied().cloned().collect::<Vec<_>>())
}

fn collect_release_weeks(all_games: &[GameView]) -> BTreeSet<(i32, u32)> {
    let today = today_ordinal();
    let current = iso_year_week(today);
    let mut weeks = BTreeSet::new();
    weeks.insert(current);
    for game in all_games {
        let Some(released) = game.released_on.as_deref().and_then(ordinal_date) else {
            continue;
        };
        weeks.insert(iso_year_week(released));
        for ahead in [7i64, 14, 21, 28] {
            let mon = monday_on_or_before(released - ahead);
            weeks.insert(iso_year_week(mon));
        }
    }
    weeks
}

/// Weeks kept in the Google index: the build week's ISO week, the previous
/// eight weeks, and every future week that actually renders at least one game
/// in "Out this week". Empty future weeks and older archive weeks stay
/// published as `noindex,follow` and are excluded from the sitemap.
fn release_week_is_live(
    year: i32,
    week: u32,
    current: (i32, u32),
    has_rendered_releases: bool,
) -> bool {
    let current_monday = monday_of_iso_week(current.0, current.1);
    let week_monday = monday_of_iso_week(year, week);
    if week_monday > current_monday {
        return has_rendered_releases;
    }
    week_monday >= current_monday - 8 * 7
}

fn release_archive_robots_meta() -> &'static str {
    "<meta name=\"robots\" content=\"noindex,follow\">"
}

/// True when the page asks crawlers not to index it (`noindex` or `noindex,follow`).
pub fn has_robots_noindex(html: &str) -> bool {
    html.contains("name=\"robots\" content=\"noindex")
}


fn release_pages(all_games: &[GameView]) -> Vec<(String, String)> {
    let today = today_ordinal();
    let (current_year, current_week) = iso_year_week(today);
    let candidates = collect_release_weeks(all_games);
    let mut generated: Vec<(i32, u32)> = Vec::new();
    for (year, week) in &candidates {
        let monday = monday_of_iso_week(*year, *week);
        let sunday = monday + 6;
        let (out, coming) = release_week_sections(all_games, monday, sunday);
        if (*year, *week) == (current_year, current_week) || !out.is_empty() || !coming.is_empty() {
            generated.push((*year, *week));
        }
    }
    generated.sort();
    let mut pages = Vec::new();
    for (index, (year, week)) in generated.iter().enumerate() {
        let monday = monday_of_iso_week(*year, *week);
        let sunday = monday + 6;
        let range = format_week_range(monday, sunday);
        let (out, coming) = release_week_sections(all_games, monday, sunday);
        let stamp = iso_week_stamp(*year, *week);
        let is_current = (*year, *week) == (current_year, current_week);
        if is_current {
            pages.push((
                format!("releases/{stamp}/index.html"),
                redirect_page("/releases/"),
            ));
        }
        let path_owned = if is_current {
            "/releases/".to_string()
        } else {
            format!("/releases/{stamp}/")
        };
        let path = path_owned.as_str();
        let page_title = if is_current {
            format!("New game releases this week ({range}) with critic scores | SourceCritic")
        } else {
            format!("New game releases ({range}) with critic scores | SourceCritic")
        };
        let intro = release_intro(&out, &coming, &range);
        let prev = if index == 0 {
            None
        } else {
            Some(generated[index - 1])
        };
        let next = generated.get(index + 1).copied();
        let crumbs = if is_current {
            breadcrumb(&[
                Crumb::new("Home", "/", false),
                Crumb::new("Releases", "/releases/", true),
            ])
        } else {
            breadcrumb(&[
                Crumb::new("Home", "/", false),
                Crumb::new("Releases", "/releases/", false),
                Crumb::new(&range, path, true),
            ])
        };
        let mut body = format!(
            "{crumbs}<h1 class=\"page\">{heading}</h1><p class=\"lead\">{intro}</p>{nav}",
            heading = if is_current {
                "Releases this week"
            } else {
                "Release archive"
            },
            nav = release_week_nav(prev, next, (current_year, current_week)),
        );
        body.push_str("<h2>Out this week</h2>");
        if out.is_empty() {
            body.push_str("<p class=\"muted\">No catalog games are dated in this window.</p>");
        } else {
            for game in &out {
                body.push_str(&release_out_row(game));
            }
        }
        body.push_str("<section class=\"release-coming\"><h2>Coming soon</h2>");
        if coming.is_empty() {
            body.push_str("<p class=\"muted\">No further dated releases in the next four weeks.</p>");
        } else {
            for game in &coming {
                body.push_str(&release_coming_row(game));
            }
        }
        body.push_str("</section>");
        if is_current {
            body.push_str(&release_vague_section(all_games, today));
        }
        let description = format!(
            "{count} out {range} plus {soon} dated in the following four weeks on SourceCritic.",
            count = count_label(out.len(), "game", "games"),
            soon = coming.len(),
        );
        let file = if is_current {
            "releases/index.html".to_string()
        } else {
            format!("releases/{stamp}/index.html")
        };
        let live = release_week_is_live(
            *year,
            *week,
            (current_year, current_week),
            !out.is_empty(),
        );
        let extra_head = if live {
            String::new()
        } else {
            release_archive_robots_meta().to_string()
        };
        pages.push((
            file,
            document(
                Section::Other,
                &page_title,
                &body,
                Some(path),
                &Seo {
                    description,
                    json_ld: release_item_list_json(&range, &out),
                    extra_head,
                    ..Seo::default()
                },
            )
            .0,
        ));
    }
    pages
}

fn discovery_pages(games: &[GameView], outlets: &[crate::db::OutletView]) -> Vec<(String, String)> {
    let mut pages = Vec::new();
    let mut divisive: Vec<&GameView> = games
        .iter()
        .filter(|game| game.review_count >= 10)
        .collect();
    divisive.sort_by(|a, b| {
        let a_std = population_std(&scored_norms(a));
        let b_std = population_std(&scored_norms(b));
        b_std.partial_cmp(&a_std).unwrap_or(std::cmp::Ordering::Equal)
    });
    divisive.truncate(40);
    let lead_std = divisive.first().map(|game| {
        population_std(&scored_norms(game))
    });
    let intro = match (divisive.first(), lead_std) {
        (Some(game), Some(std)) => format!(
            "{} games with at least 10 scored reviews, ordered by how far the outlets sit from each other. {} leads, with a standard deviation of {:.1} points.",
            divisive.len(),
            esc(&game.title),
            std
        ),
        _ => "Not enough reviews yet to rank disagreements between outlets.".into(),
    };
    pages.push(list_page(
        "most-divisive/index.html",
        "/most-divisive/",
        "Most divisive games | SourceCritic",
        "Most divisive",
        &format!("<p class=\"lead\">{intro}</p>"),
        &intro.replace("&amp;", "&"),
        &divisive,
        true,
        "",
    ));

    let mut gaps: Vec<&GameView> = games
        .iter()
        .filter(|game| game.review_count >= 10)
        .filter(|game| game.agg_score.is_some() && game.simple_mean.is_some())
        .collect();
    gaps.sort_by(|a, b| {
        let a_gap = (a.agg_score.unwrap_or(0.0) - a.simple_mean.unwrap_or(0.0)).abs();
        let b_gap = (b.agg_score.unwrap_or(0.0) - b.simple_mean.unwrap_or(0.0)).abs();
        b_gap.partial_cmp(&a_gap).unwrap_or(std::cmp::Ordering::Equal)
    });
    gaps.truncate(40);
    let gap_intro = if let Some(game) = gaps.first() {
        let gap = (game.agg_score.unwrap_or(0.0) - game.simple_mean.unwrap_or(0.0)).abs();
        format!(
            "Where the adjusted SourceCritic score moves furthest from a plain average. {} differs by {:.0} points.",
            esc(&game.title),
            gap
        )
    } else {
        "No scored games yet.".into()
    };
    pages.push(list_page(
        "disagreements/index.html",
        "/disagreements/",
        "Where SourceCritic disagrees with the average | SourceCritic",
        "Biggest gaps",
        &format!("<p class=\"lead\">{gap_intro}</p>"),
        &gap_intro.replace("&amp;", "&"),
        &gaps,
        false,
        "",
    ));

    let mut generous: Vec<&crate::db::OutletView> = outlets.iter().filter(|outlet| outlet.n >= 20).collect();
    generous.sort_by(|a, b| b.mu_prime.partial_cmp(&a.mu_prime).unwrap_or(std::cmp::Ordering::Equal));
    let mut harsh = generous.clone();
    harsh.sort_by(|a, b| a.mu_prime.partial_cmp(&b.mu_prime).unwrap_or(std::cmp::Ordering::Equal));
    generous.truncate(15);
    harsh.truncate(15);
    let rank_intro = match (generous.first(), harsh.first()) {
        (Some(high), Some(low)) => format!(
            "Habits already shrunk toward the catalog. {} scores highest on average (μ′ {}); {} scores lowest (μ′ {}).",
            esc(&high.name),
            fmt_num(high.mu_prime),
            esc(&low.name),
            fmt_num(low.mu_prime)
        ),
        _ => "Outlet habits appear once a publication has at least 20 scored reviews.".into(),
    };
    let habits = breadcrumb(&[
        Crumb::new("Home", "/", false),
        Crumb::new("Outlets", "/outlets/", false),
        Crumb::new("Outlet habits", "/outlets/ranking/", true),
    ]);
    let mut body = format!(
        "{habits}<h1 class=\"page\">Outlet habits</h1><p class=\"lead\">{rank_intro}</p><h2>Most generous</h2><div id=\"outlet-list\">"
    );
    for outlet in &generous {
        body.push_str(&habit_row(outlet));
    }
    body.push_str("</div><h2>Harshest</h2><div>");
    for outlet in &harsh {
        body.push_str(&habit_row(outlet));
    }
    body.push_str("</div>");
    pages.push((
        "outlets/ranking/index.html".into(),
        document(
            Section::Outlets,
            "Most generous and harshest outlets | SourceCritic",
            &body,
            Some("/outlets/ranking/"),
            &Seo {
                description: rank_intro.replace("&amp;", "&"),
                json_ld: String::new(),
                image: None,
                extra_head: String::new(),
            },
        )
        .0,
    ));

    let best_home = breadcrumb(&[
        Crumb::new("Home", "/", false),
        Crumb::new("Best of", "/best/", true),
    ]);
    let mut best_index = format!(
        "{best_home}<h1 class=\"page\">Best of</h1><p class=\"lead\">Highest SourceCritic scores for a platform and a year, among games with at least 5 reviews.</p><div>",
    );
    let mut best_count = 0usize;
    let platform_keys = collect_platforms(games);
    let year_list = collect_years(games);
    for (key, label) in platform_keys
        .iter()
        .filter(|(key, _)| best_platform_keys().contains(&key.as_str()))
    {
        let mut platform_years_linked = Vec::new();
        let mut emitted_legacy = false;
        for year in &year_list {
            let mut picked = scored_on(games, key, *year);
            if picked.len() < 5 {
                if has_legacy_release(games, key, *year) {
                    emitted_legacy = true;
                    let target = format!("/best/{key}/");
                    pages.push((
                        format!("best/{key}/{year}/index.html"),
                        redirect_page(&target),
                    ));
                }
                continue;
            }
            picked.truncate(25);
            let (intro_html, description) = best_year_copy(label, key, *year, &picked);
            let path = format!("/best/{key}/{year}/");
            let crumbs = breadcrumb(&[
                Crumb::new("Home", "/", false),
                Crumb::new("Best of", "/best/", false),
                Crumb::new(label, &format!("/best/{key}/"), false),
                Crumb::new(&year.to_string(), &path, true),
            ]);
            pages.push(list_page(
                &format!("best/{key}/{year}/index.html"),
                &path,
                &format!("Best {label} games of {year} | SourceCritic"),
                &format!("Best {label} games of {year}"),
                &intro_html,
                &description,
                &picked,
                false,
                &crumbs,
            ));
            platform_years_linked.push((*year, path.clone()));
            best_index.push_str(&format!(
                "<a class=\"row\" href=\"{path}\"><span><strong>Best {label} games of {year}</strong></span></a>"
            ));
            best_count += 1;
        }
        if !platform_years_linked.is_empty() || emitted_legacy {
            let crumbs = breadcrumb(&[
                Crumb::new("Home", "/", false),
                Crumb::new("Best of", "/best/", false),
                Crumb::new(label, &format!("/best/{key}/"), true),
            ]);
            let mut body = format!(
                "{crumbs}<h1 class=\"page\">Best {label} games</h1><p class=\"lead\">Years with at least five scored games that launched on {label}.</p><div>"
            );
            if platform_years_linked.is_empty() {
                body.push_str("<p class=\"empty\">No year has five scored games yet.</p>");
            }
            for (year, path) in &platform_years_linked {
                body.push_str(&format!(
                    "<a class=\"row\" href=\"{path}\"><span><strong>{label} {year}</strong></span></a>"
                ));
            }
            body.push_str("</div>");
            pages.push((
                format!("best/{key}/index.html"),
                document(
                    Section::Other,
                    &format!("Best {label} games | SourceCritic"),
                    &body,
                    Some(&format!("/best/{key}/")),
                    &Seo {
                        description: format!("Best {label} games by release year."),
                        ..Seo::default()
                    },
                )
                .0,
            ));
        }
    }
    best_index.push_str("</div>");
    if best_count == 0 {
        best_index.push_str("<p class=\"empty\">No platform-year has five scored games yet.</p>");
    }
    pages.push((
        "best/index.html".into(),
        document(
            Section::Other,
            "Best games by platform and year | SourceCritic",
            &best_index,
            Some("/best/"),
            &Seo {
                description: "Lists of the highest SourceCritic scores by platform and year.".into(),
                ..Seo::default()
            },
        )
        .0,
    ));
    pages
}

fn list_page(
    file: &str,
    path: &str,
    title: &str,
    heading: &str,
    intro_html: &str,
    description: &str,
    games: &[&GameView],
    show_spread: bool,
    crumbs: &str,
) -> (String, String) {
    let mut body = format!(
        "{crumbs}<h1 class=\"page\">{heading}</h1>{intro_html}<div id=\"game-list\">",
        heading = esc(heading),
        intro_html = intro_html,
    );
    for game in games {
        let slug = public_slug(&game.slug, &game.title);
        let reviews = count_label(game.review_count as usize, "review", "reviews");
        // Most divisive is ranked by how far outlets sit from each other, so the
        // row shows that standard deviation and not the score-versus-mean gap.
        let (detail, figures) = if show_spread {
            let spread = population_std(&scored_norms(game));
            (
                esc(&reviews),
                format!(
                    "<span class=\"score-pair\">\
                       <span class=\"score-pair-item\">{html}<small>std</small></span>\
                     </span>",
                    html = score_figure(spread, "score-compact score-open", ""),
                ),
            )
        } else {
            let score = game.agg_score.unwrap_or(0.0);
            let mean = game.simple_mean.unwrap_or(0.0);
            let gap = score - mean;
            let tone = if gap > 0.05 {
                "cmp-low"
            } else if gap < -0.05 {
                "cmp-high"
            } else {
                ""
            };
            let paint = |html: String| -> String {
                if tone.is_empty() {
                    html
                } else {
                    format!("<span class=\"{tone}\">{html}</span>")
                }
            };
            (
                format!(
                    "{reviews} · gap {gap}",
                    reviews = esc(&reviews),
                    gap = paint(score_figure(gap, "score-compact score-meta-num", "")),
                ),
                format!(
                    "<span class=\"score-pair\">\
                       <span class=\"score-pair-item\">{score_html}<small>score</small></span>\
                       <span class=\"score-pair-item\">{mean_html}<small>mean</small></span>\
                     </span>",
                    score_html = paint(score_figure(score, "score-compact", "")),
                    mean_html = paint(score_figure(mean, "score-compact", "")),
                ),
            )
        };
        body.push_str(&format!(
            "<a class=\"row\" href=\"/game/{slug}/\">\
               <span class=\"title-block\"><strong>{title}</strong>\
                 <small>{detail}</small></span>\
               {figures}\
             </a>",
            slug = esc(&slug),
            title = esc(&game.title),
            detail = detail,
            figures = figures,
        ));
    }
    body.push_str("</div>");
    let owned: Vec<GameView> = games.iter().map(|game| (*game).clone()).collect();
    (
        file.to_string(),
        document(
            Section::Other,
            title,
            &body,
            Some(path),
            &Seo {
                description: description.to_string(),
                json_ld: item_list_json(heading, &owned),
                image: Some(format!("{SITE_URL}/og-default.png")),
                extra_head: String::new(),
            },
        )
        .0,
    )
}

fn count_label(n: usize, singular: &str, plural: &str) -> String {
    super::consensus::count_label(n, singular, plural)
}

fn best_copy_variant(platform: &str, year: i32) -> usize {
    let mut hash: u32 = 2166136261;
    for byte in platform.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(16777619);
    }
    for byte in year.to_string().as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(16777619);
    }
    (hash as usize) % 4
}

fn best_year_stats<'a>(games: &[&'a GameView]) -> BestYearStats<'a> {
    let count = games.len();
    let avg = if count == 0 {
        0.0
    } else {
        games
            .iter()
            .filter_map(|game| game.agg_score)
            .sum::<f64>()
            / count as f64
    };
    let provisional = games
        .iter()
        .filter(|game| game.review_count > 0 && game.review_count < 10)
        .count();
    let mut outlet_counts: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for game in games {
        for review in game.reviews.iter().filter(|review| counts_for_score(review)) {
            *outlet_counts
                .entry((review.outlet_slug.as_str(), review.outlet_name.as_str()))
                .or_insert(0) += 1;
        }
    }
    let mut outlets: Vec<(&str, usize)> = outlet_counts
        .into_iter()
        .map(|((_, name), n)| (name, n))
        .collect();
    outlets.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    BestYearStats {
        count,
        avg,
        provisional,
        outlets,
        top: games.iter().copied().take(3).collect(),
    }
}

struct BestYearStats<'a> {
    count: usize,
    avg: f64,
    provisional: usize,
    outlets: Vec<(&'a str, usize)>,
    top: Vec<&'a GameView>,
}

fn best_game_score_phrase(game: &GameView, html: bool) -> String {
    let title = if html {
        esc(&game.title)
    } else {
        game.title.clone()
    };
    let score = fmt_score(game.agg_score.unwrap_or(0.0));
    let reviews = count_label(game.review_count as usize, "review", "reviews");
    format!("{title}, {score} from {reviews}")
}

fn best_leader_clause(game: &GameView, html: bool) -> String {
    let title = if html {
        esc(&game.title)
    } else {
        game.title.clone()
    };
    let score = fmt_score(game.agg_score.unwrap_or(0.0));
    let reviews = count_label(game.review_count as usize, "review", "reviews");
    if game.review_count >= 3 {
        format!("{title} leads at {score} from {reviews}")
    } else {
        format!("{title} is the highest-scored so far at {score} from {reviews}")
    }
}

fn best_podium_paragraph(games: &[&GameView], html: bool) -> String {
    let Some(leader) = games.first() else {
        return String::new();
    };
    let leader_clause = best_leader_clause(leader, html);
    let rest: Vec<String> = games
        .iter()
        .skip(1)
        .take(2)
        .map(|game| best_game_score_phrase(game, html))
        .collect();
    match rest.as_slice() {
        [] => format!("{leader_clause}."),
        [one] => format!("{leader_clause}. Next is {one}."),
        [one, two] => format!("{leader_clause}. Next are {one}; and {two}."),
        _ => unreachable!(),
    }
}

fn best_outlet_names(outlets: &[(&str, usize)], html: bool) -> String {
    let names: Vec<String> = outlets
        .iter()
        .take(3)
        .map(|(name, _)| {
            if html {
                esc(name)
            } else {
                (*name).to_string()
            }
        })
        .collect();
    match names.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [one, two] => format!("{one} and {two}"),
        [one, two, three] => format!("{one}, {two}, and {three}"),
        _ => unreachable!(),
    }
}

fn best_provisional_sentence(count: usize) -> Option<String> {
    if count == 0 {
        return None;
    }
    Some(if count == 1 {
        "1 game still carries a provisional score with fewer than 10 reviews.".into()
    } else {
        format!(
            "{count} games still carry a provisional score with fewer than 10 reviews."
        )
    })
}

fn best_score_method_sentence(html: bool) -> String {
    if html {
        "Games are ordered by SourceCritic score; see <a href=\"/score/\">how the SourceCritic score is calculated</a>."
            .into()
    } else {
        "Games are ordered by SourceCritic score.".into()
    }
}

fn join_paragraphs(parts: &[String], html: bool) -> String {
    if html {
        parts
            .iter()
            .enumerate()
            .map(|(index, part)| {
                if index == 0 {
                    format!("<p class=\"lead\">{part}</p>")
                } else {
                    format!("<p>{part}</p>")
                }
            })
            .collect()
    } else {
        parts.join(" ")
    }
}

/// Data-only opening copy for `/best/{platform}/{year}/` (HTML + meta description).
fn best_year_copy(
    label: &str,
    platform: &str,
    year: i32,
    games: &[&GameView],
) -> (String, String) {
    let stats = best_year_stats(games);
    let description = best_year_meta(label, year, &stats);
    if stats.count < 3 {
        let leader = stats.top.first().copied();
        let html = match leader {
            Some(game) => {
                let phrase = best_leader_clause(game, true);
                format!(
                    "<p class=\"lead\">This {label} {year} list has {games} with verifiable critic reviews averaging {avg}; {phrase}.</p>",
                    games = count_label(stats.count, "game", "games"),
                    avg = fmt_score(stats.avg),
                )
            }
            None => format!(
                "<p class=\"lead\">No scored {label} games from {year} meet the list threshold yet.</p>"
            ),
        };
        return (html, description);
    }

    let variant = best_copy_variant(platform, year);
    let games_label = count_label(stats.count, "game", "games");
    let avg = fmt_score(stats.avg);
    let outlets_label = count_label(stats.outlets.len(), "outlet", "outlets");
    let top_outlets = best_outlet_names(&stats.outlets, true);
    let podium = best_podium_paragraph(&stats.top, true);
    let provisional = best_provisional_sentence(stats.provisional);
    let method = best_score_method_sentence(true);

    let count_avg = format!(
        "This list covers {games_label} released on {label} in {year} that have verifiable critic reviews on SourceCritic. Taken together, their SourceCritic scores average {avg}."
    );
    let outlets = if stats.outlets.is_empty() {
        format!("No outlet reviews are attached to these titles yet. {method}")
    } else if top_outlets.is_empty() {
        format!(
            "{outlets_label} published the verifiable reviews counted on this page. {method}"
        )
    } else {
        format!(
            "{outlets_label} published the verifiable reviews counted on this page; {top_outlets} contributed the most. {method}"
        )
    };
    let mut paragraphs = match variant {
        0 => vec![count_avg, podium.clone(), outlets],
        1 => vec![
            format!("{podium} That is the top of the {label} {year} list."),
            format!(
                "The ranking includes {games_label} with verifiable critic reviews and an average SourceCritic score of {avg} across the full list."
            ),
            outlets,
        ],
        2 => vec![
            if stats.outlets.is_empty() {
                format!(
                    "This {label} {year} ranking draws on verifiable critic reviews across {games_label} that cleared the list threshold."
                )
            } else {
                format!(
                    "{outlets_label} published the verifiable reviews behind this {label} {year} ranking; {top_outlets} appear most often among those outlets."
                )
            },
            format!(
                "The page covers {games_label} that meet the review floor for this list, with an average SourceCritic score of {avg}."
            ),
            format!("{podium} {method}"),
        ],
        _ => vec![
            format!(
                "{games_label} released on {label} in {year} appear here, ordered by SourceCritic score (see <a href=\"/score/\">how the SourceCritic score is calculated</a>). Across the list, those scores average {avg}."
            ),
            podium.clone(),
            if stats.outlets.is_empty() {
                "No outlet totals are available for this list yet.".into()
            } else {
                format!(
                    "{outlets_label} contributed verifiable reviews to the titles below; the busiest are {top_outlets}."
                )
            },
        ],
    };
    if let Some(sentence) = provisional {
        // Keep provisional facts on the last paragraph without inventing claims.
        if let Some(last) = paragraphs.last_mut() {
            last.push(' ');
            last.push_str(&sentence);
        }
    }
    (join_paragraphs(&paragraphs, true), description)
}

fn best_year_meta(label: &str, year: i32, stats: &BestYearStats<'_>) -> String {
    let games = count_label(stats.count, "game", "games");
    let avg = fmt_score(stats.avg);
    let mut meta = if let Some(leader) = stats.top.first() {
        let score = fmt_score(leader.agg_score.unwrap_or(0.0));
        let reviews = count_label(leader.review_count as usize, "review", "reviews");
        format!(
            "{games} on {label} from {year} average {avg}. {}: {score} from {reviews}.",
            leader.title
        )
    } else {
        format!("Best {label} games from {year}.")
    };
    if meta.chars().count() > 159 {
        if let Some(leader) = stats.top.first() {
            let score = fmt_score(leader.agg_score.unwrap_or(0.0));
            meta = format!(
                "{games} on {label} ({year}) avg {avg}. {}: {score}.",
                leader.title
            );
        }
        if meta.chars().count() > 159 {
            let mut clipped: String = meta.chars().take(156).collect();
            while clipped.ends_with(' ') {
                clipped.pop();
            }
            clipped.push_str("...");
            meta = clipped;
        }
    }
    meta
}

/// Print recovered / archived / excluded counts from the last recovery report
/// and from the live DB verifiable flags.
pub(crate) fn print_verifiability_report(db: &crate::db::Database) -> Result<(), String> {
    let mut recovered = 0usize;
    let mut archived = 0usize;
    let mut excluded = 0usize;
    if let Ok(raw) = std::fs::read_to_string("data/verifiability_report.json") {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) {
            recovered = value
                .pointer("/totals/recovered")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as usize;
            archived = value
                .pointer("/totals/archived")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as usize;
            excluded = value
                .pointer("/totals/excluded")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as usize;
            eprintln!(
                "verifiability report: recovered={recovered} archived={archived} excluded={excluded}"
            );
            if let Some(outlets) = value.get("outlets").and_then(|v| v.as_object()) {
                let mut rows: Vec<_> = outlets.iter().collect();
                rows.sort_by(|a, b| {
                    let ae = a.1.get("excluded").and_then(|v| v.as_u64()).unwrap_or(0);
                    let be = b.1.get("excluded").and_then(|v| v.as_u64()).unwrap_or(0);
                    be.cmp(&ae).then_with(|| a.0.cmp(b.0))
                });
                for (slug, row) in rows.into_iter().take(15) {
                    eprintln!(
                        "  {slug}: recovered={} archived={} excluded={}",
                        row.get("recovered").and_then(|v| v.as_u64()).unwrap_or(0),
                        row.get("archived").and_then(|v| v.as_u64()).unwrap_or(0),
                        row.get("excluded").and_then(|v| v.as_u64()).unwrap_or(0),
                    );
                }
            }
        }
    }
    let mut live_ok = 0usize;
    let mut live_bad = 0usize;
    for game in db.list_games().map_err(|e| e.to_string())? {
        for review in &game.reviews {
            if !is_public_outlet(&review.outlet_slug) || review.outlet_slug == "kotaku" {
                continue;
            }
            if !review.raw_score.is_some_and(|score| score.is_finite()) {
                continue;
            }
            if counts_for_score(review) {
                live_ok += 1;
            } else {
                live_bad += 1;
            }
        }
    }
    eprintln!(
        "verifiability live: counted={live_ok} excluded_from_score={live_bad} (report recovered={recovered} archived={archived} excluded={excluded})"
    );
    if let Ok(raw) = std::fs::read_to_string("data/review_content_mismatches.json") {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) {
            let n = value
                .get("mismatch_count")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            eprintln!("content mismatches: {n}");
            if let Some(totals) = value.get("totals_per_outlet").and_then(|v| v.as_object()) {
                let mut rows: Vec<_> = totals.iter().collect();
                rows.sort_by(|a, b| {
                    let ae = a.1.as_u64().unwrap_or(0);
                    let be = b.1.as_u64().unwrap_or(0);
                    be.cmp(&ae).then_with(|| a.0.cmp(b.0))
                });
                for (slug, count) in rows.into_iter().take(10) {
                    eprintln!("  {slug}: {}", count.as_u64().unwrap_or(0));
                }
            }
        }
    }
    Ok(())
}

/// Fail the build when a known content mismatch is still counted toward scores.
pub(crate) fn audit_content_mismatches(db: &crate::db::Database) -> Result<(), String> {
    let raw = match std::fs::read_to_string("data/review_content_mismatches.json") {
        Ok(raw) => raw,
        Err(_) => return Ok(()),
    };
    let value: serde_json::Value =
        serde_json::from_str(&raw).map_err(|e| format!("content mismatches JSON: {e}"))?;
    let Some(rows) = value.get("mismatches").and_then(|v| v.as_array()) else {
        return Ok(());
    };
    let games = db.list_games().map_err(|e| e.to_string())?;
    let mut indexed: std::collections::HashMap<(String, String, String), &crate::db::ReviewView> =
        std::collections::HashMap::new();
    for game in &games {
        for review in &game.reviews {
            let url = review
                .review_url
                .as_deref()
                .or(review.archive_url.as_deref())
                .unwrap_or("")
                .to_string();
            indexed.insert(
                (game.slug.clone(), review.outlet_slug.clone(), url),
                review,
            );
        }
    }
    for row in rows {
        let game = row
            .get("game_slug")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let outlet = row
            .get("outlet_slug")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let url = row.get("url").and_then(|v| v.as_str()).unwrap_or("");
        let reason = row
            .get("reason")
            .and_then(|v| v.as_str())
            .unwrap_or("mismatch");
        if game.is_empty() || outlet.is_empty() {
            continue;
        }
        let key = (game.to_string(), outlet.to_string(), url.to_string());
        let Some(review) = indexed.get(&key).copied().or_else(|| {
            // URL in the report may be archive vs original; match outlet+game only
            // when the listed URL is a prefix/suffix match on either field.
            games.iter().find_map(|g| {
                if g.slug != game {
                    return None;
                }
                g.reviews.iter().find(|r| {
                    r.outlet_slug == outlet
                        && (r.review_url.as_deref() == Some(url)
                            || r.archive_url.as_deref() == Some(url)
                            || url.is_empty())
                })
            })
        }) else {
            continue;
        };
        if counts_for_score(review) {
            return Err(format!(
                "counted review still in content mismatch list: {game} / {outlet} ({reason}) {url}"
            ));
        }
    }
    Ok(())
}

pub(crate) fn audit_pages(files: &[(String, String)]) -> Result<(), String> {
    const MOJIBAKE: &[&str] = &[
        "Ã©", "Ã¡", "Ã­", "Ã³", "Ãº", "Ã±", "Ã£", "Ã§", "â€™", "â€œ", "â€“", "â€”", "ï¿½",
    ];
    let mut game_titles: BTreeMap<String, String> = BTreeMap::new();
    let mut game_descriptions: BTreeMap<String, String> = BTreeMap::new();
    for (path, html) in files {
        for marker in MOJIBAKE {
            if html.contains(marker) {
                return Err(format!("{path} contains mojibake {marker}"));
            }
        }
        if html.contains("YOUR_") {
            return Err(format!("{path} publishes a placeholder id"));
        }
        if !(path.starts_with("game/") || path.starts_with("outlet/")) {
            continue;
        }
        for bad in ["savethechildren.org", "metacritic.com", "opencritic.com", "proofpoint.com", "anyforsoft.com"] {
            if html.contains(bad) {
                return Err(format!("{path} links to {bad}"));
            }
        }
        if !path.starts_with("game/") || refresh_target(html).is_some() {
            continue;
        }
        let draft_score_page = html.contains("name=\"robots\" content=\"noindex\"")
            && (html.contains("Reviews coming in") || html.contains(">No score yet</span>"));
        let listed = html.matches("<div class=\"review\"").count();
        let shown = hero_review_count(html).ok_or_else(|| format!("{path} has no review total"))?;
        if shown != listed {
            return Err(format!("{path} shows {shown} reviews but lists {listed}"));
        }
        if draft_score_page {
            if html.contains("aggregateRating") {
                return Err(format!("{path} draft page must not publish aggregateRating"));
            }
            if listed >= 1 && !counted_reviews_have_verifiable_links(html) {
                return Err(format!(
                    "{path} has a counted review without an article or archive URL"
                ));
            }
        } else if listed >= 1 {
            match hero_adjusted_score(html) {
                None => {
                    return Err(format!(
                        "{path} has {listed} scored review(s) but no adjusted score"
                    ));
                }
                Some(score) if !score.is_finite() || score == 0.0 => {
                    return Err(format!(
                        "{path} has {listed} scored review(s) but adjusted score is {score}"
                    ));
                }
                Some(_) => {}
            }
            if !has_rating_count(html, listed) {
                return Err(format!("{path} ratingCount is not {listed}"));
            }
            if !counted_reviews_have_verifiable_links(html) {
                return Err(format!(
                    "{path} has a counted review without an article or archive URL"
                ));
            }
        } else if html.contains("aggregateRating") {
            return Err(format!("{path} has aggregateRating with {listed} reviews"));
        }
        if !html.contains("id=\"critics-say\"") {
            return Err(format!("{path} is missing the critics-say block"));
        }
        if listed == 0 && !html.contains("no critic consensus") {
            return Err(format!("{path} empty score page lacks consensus empty state"));
        }
        if let Some(foreign) = critics_say_foreign_citation(html) {
            return Err(format!(
                "{path} critics-say cites {foreign} which is not among on-page review links"
            ));
        }
        let page_title = html_title(html).ok_or_else(|| format!("{path} has no <title>"))?;
        if let Some(other) = game_titles.insert(page_title.clone(), path.clone()) {
            return Err(format!(
                "{path} and {other} share the same <title>: {page_title}"
            ));
        }
        let page_description = meta_description(html)
            .ok_or_else(|| format!("{path} has no meta description"))?;
        if let Some(other) = game_descriptions.insert(page_description.clone(), path.clone()) {
            return Err(format!(
                "{path} and {other} share the same meta description"
            ));
        }
        if let Some(start) = html.find("<p class=\"excerpt\">") {
            let rest = &html[start..];
            if let Some(end) = rest.find("</p>") {
                let text = &rest["<p class=\"excerpt\">".len()..end];
                if text.chars().count() > 320 {
                    return Err(format!("{path} excerpt is longer than 300 characters"));
                }
            }
        }
    }

    let mut content = BTreeSet::new();
    let mut redirects = BTreeSet::new();
    for (path, html) in files {
        if refresh_target(html).is_some() {
            if !html.contains("name=\"robots\" content=\"noindex\"") {
                return Err(format!("{path} redirect is missing noindex"));
            }
            if html.contains("BreadcrumbList") {
                return Err(format!("{path} redirect publishes a breadcrumb"));
            }
            if let Some(url) = file_url(path) {
                redirects.insert(url);
            }
            continue;
        }
        if let Some(url) = file_url(path) {
            content.insert(url);
        }
        if needs_breadcrumb(path)
            && (!html.contains("aria-label=\"Breadcrumb\"") || !html.contains("BreadcrumbList"))
        {
            return Err(format!("{path} is missing a breadcrumb"));
        }
    }
    for (path, html) in files {
        if refresh_target(html).is_some() {
            continue;
        }
        for href in anchor_hrefs(&without_scripts(html)) {
            let Some(url) = normalize_href(&href) else {
                continue;
            };
            if redirects.contains(&url) {
                return Err(format!("{path} links to redirect {url}"));
            }
            if !content.contains(&url) {
                return Err(format!("{path} links to missing {url}"));
            }
        }
    }
    Ok(())
}

fn needs_breadcrumb(path: &str) -> bool {
    path.starts_with("game/")
        || path.starts_with("outlet/")
        || path.starts_with("releases/")
        || path == "outlets/index.html"
        || path == "outlets/ranking/index.html"
        || path.starts_with("best/")
}

fn file_url(path: &str) -> Option<String> {
    if path == "404.html" {
        return None;
    }
    if path == "index.html" {
        return Some("/".to_string());
    }
    path.strip_suffix("/index.html")
        .map(|dir| format!("/{dir}/"))
}

fn has_rating_count(html: &str, count: usize) -> bool {
    let needle = format!("\"ratingCount\":{count}");
    let mut rest = html;
    while let Some(index) = rest.find(&needle) {
        let after = index + needle.len();
        let next = rest[after..].chars().next();
        if !next.is_some_and(|ch| ch.is_ascii_digit()) {
            return true;
        }
        rest = &rest[after..];
    }
    false
}

fn html_title(html: &str) -> Option<String> {
    let rest = html.split("<title>").nth(1)?;
    let title = rest.split("</title>").next()?;
    Some(title.replace("&amp;", "&").replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">"))
}

fn meta_description(html: &str) -> Option<String> {
    let marker = "name=\"description\" content=\"";
    let rest = html.split(marker).nth(1)?;
    let value = rest.split('"').next()?;
    Some(value.replace("&amp;", "&").replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">"))
}

/// URLs cited inside `#critics-say` that do not appear as review/archive links on the page.
fn critics_say_foreign_citation(html: &str) -> Option<String> {
    let section = critics_say_section_html(html)?;
    let allowed = review_link_hrefs(html);
    for href in anchor_hrefs(section) {
        if !(href.starts_with("http://") || href.starts_with("https://")) {
            continue;
        }
        if !allowed.contains(&href) {
            return Some(href);
        }
    }
    None
}

fn critics_say_section_html(html: &str) -> Option<&str> {
    let start = html.find("id=\"critics-say\"")?;
    let rest = &html[start..];
    let end = rest.find("</section>").map(|index| index + "</section>".len())?;
    Some(&rest[..end])
}

fn review_link_hrefs(html: &str) -> BTreeSet<String> {
    let mut hrefs = BTreeSet::new();
    // Counted review cards and unscored notes both expose source anchors.
    for chunk_start in html.match_indices("class=\"source\"").map(|(i, _)| i) {
        let mut end = (chunk_start + 500).min(html.len());
        while end < html.len() && !html.is_char_boundary(end) {
            end += 1;
        }
        let window = &html[chunk_start..end];
        for href in anchor_hrefs(window) {
            if href.starts_with("http://") || href.starts_with("https://") {
                hrefs.insert(href);
            }
        }
    }
    hrefs
}

fn without_scripts(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(start) = rest.find("<script") {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find("</script>") else {
            break;
        };
        rest = &rest[start + end + "</script>".len()..];
    }
    out.push_str(rest);
    out
}

fn anchor_hrefs(html: &str) -> Vec<String> {
    let mut hrefs = Vec::new();
    let mut rest = html;
    while let Some(start) = rest.find("<a ") {
        rest = &rest[start + 3..];
        let Some(tag_end) = rest.find('>') else {
            break;
        };
        let tag = &rest[..tag_end];
        rest = &rest[tag_end + 1..];
        let Some(href_at) = tag.find("href=\"") else {
            continue;
        };
        let value = &tag[href_at + 6..];
        let Some(end) = value.find('"') else {
            continue;
        };
        hrefs.push(value[..end].to_string());
    }
    hrefs
}

fn normalize_href(href: &str) -> Option<String> {
    let href = href.split(['?', '#']).next().unwrap_or(href);
    if href.is_empty()
        || href.starts_with("mailto:")
        || href.starts_with("http://")
        || href.starts_with("https://")
        || href.starts_with("//")
    {
        return None;
    }
    if !href.starts_with('/') {
        return None;
    }
    if href == "/" {
        return Some("/".to_string());
    }
    if href.rsplit('/').next().is_some_and(|tail| tail.contains('.')) {
        return None;
    }
    if href.ends_with('/') {
        Some(href.to_string())
    } else {
        Some(format!("{href}/"))
    }
}

fn hero_review_count(html: &str) -> Option<usize> {
    // The script in the head also says "Simple mean" and "review", so the
    // published total is the hero's data-count, not the first digit in the page.
    let rest = html.split("id=\"score-hero-meta\"").nth(1)?;
    let tag = rest.split('>').next()?;
    let count = tag.split("data-count=\"").nth(1)?.split('"').next()?;
    count.parse().ok()
}

/// Reads the hero's published adjusted score. `None` when the page says
/// "No score yet" or the attribute is missing.
fn hero_adjusted_score(html: &str) -> Option<f64> {
    let rest = html.split("id=\"score-hero-value\"").nth(1)?;
    if rest.trim_start().starts_with(">No score yet")
        || rest.trim_start().starts_with(">Reviews coming in")
    {
        return None;
    }
    let tag = rest.split('>').next()?;
    let raw = tag.split("data-score=\"").nth(1)?.split('"').next()?;
    raw.parse().ok()
}

/// Every counted review card must expose an article or archive link.
fn counted_reviews_have_verifiable_links(html: &str) -> bool {
    let mut rest = html;
    while let Some(start) = rest.find("<div class=\"review\"") {
        rest = &rest[start..];
        let Some(end) = rest.find("</div>") else {
            return false;
        };
        let card = &rest[..end];
        rest = &rest[end + 5..];
        let has_original = card.contains(">Read original review<");
        let has_archive = card.contains(">Read archived review<");
        if !has_original && !has_archive {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn week_carousel_keeps_top_three_by_hypes() {
        let monday = monday_of_iso_week(iso_year_week(today_ordinal()).0, iso_year_week(today_ordinal()).1);
        let (y, m, d) = civil_from_days(monday);
        let day = format!("{y:04}-{m:02}-{d:02}");
        let mut games = Vec::new();
        for (slug, title, hypes) in [
            ("low", "Low Hype", 1i64),
            ("mid", "Mid Hype", 50),
            ("top", "Top Hype", 900),
            ("also", "Also Hyped", 200),
            ("noise", "Noise", 0),
        ] {
            let mut game = bare_game(slug, title, 2026, &["pc"], None);
            game.released_on = Some(day.clone());
            game.hypes = hypes;
            games.push(game);
        }
        let html = week_carousel(&games);
        assert!(html.contains("Top Hype"), "{html}");
        assert!(html.contains("Also Hyped"), "{html}");
        assert!(html.contains("Mid Hype"), "{html}");
        assert!(!html.contains("Low Hype"), "{html}");
        assert!(!html.contains("<strong>Noise</strong>"), "{html}");
        assert_eq!(html.matches("class=\"release-row\"").count(), 3, "{html}");
        assert!(html.contains("week-days"), "{html}");
        assert!(html.contains("data-week-day"), "{html}");
        assert!(!html.contains("No dated releases this week"), "{html}");
    }

    #[test]
    fn week_carousel_falls_back_when_week_has_no_dated_releases() {
        let today = today_ordinal();
        let (year, week) = iso_year_week(today);
        let monday = monday_of_iso_week(year, week);
        let sunday = monday + 6;
        let (y, m, d) = civil_from_days(sunday + 10);
        let soon_day = format!("{y:04}-{m:02}-{d:02}");
        let mut noise = dated_game("noise", "Noise", &{
            let (ny, nm, nd) = civil_from_days(monday);
            format!("{ny:04}-{nm:02}-{nd:02}")
        }, &["pc"], 0);
        noise.reviews.clear();
        let mut first = dated_game("soon-a", "Coming First", &soon_day, &["pc"], 20);
        first.reviews = vec![bare_review(
            "Soon.",
            "https://www.ign.com/articles/coming-first-review",
            &[],
        )];
        let mut second = dated_game("soon-b", "Coming Second", &soon_day, &["pc"], 10);
        second.reviews = vec![bare_review(
            "Soon.",
            "https://www.ign.com/articles/coming-second-review",
            &[],
        )];
        let mut third = dated_game("soon-c", "Coming Third", &soon_day, &["pc"], 8);
        third.reviews = vec![bare_review(
            "Soon.",
            "https://www.ign.com/articles/coming-third-review",
            &[],
        )];
        let mut fourth = dated_game("soon-d", "Coming Fourth", &soon_day, &["pc"], 6);
        fourth.reviews = vec![bare_review(
            "Soon.",
            "https://www.ign.com/articles/coming-fourth-review",
            &[],
        )];
        let html = week_carousel(&[noise, first, second, third, fourth]);
        assert!(html.contains("No dated releases this week"), "{html}");
        assert!(html.contains("href=\"/releases/\""), "{html}");
        assert!(!html.contains("No releases dated this day."), "{html}");
        assert!(!html.contains("week-days"), "{html}");
        assert!(!html.contains("data-week-day"), "{html}");
        assert!(!html.contains("<strong>Noise</strong>"), "{html}");
        assert!(html.contains("Coming First"), "{html}");
        assert!(html.contains("Coming Second"), "{html}");
        assert!(html.contains("Coming Third"), "{html}");
        assert!(!html.contains("Coming Fourth"), "{html}");
        assert_eq!(html.matches("class=\"release-row\"").count(), 3, "{html}");
    }

    fn iso_day(ordinal: i64) -> String {
        let (y, m, d) = civil_from_days(ordinal);
        format!("{y:04}-{m:02}-{d:02}")
    }

    fn reviewed_dated(slug: &str, title: &str, day: &str, hypes: i64) -> GameView {
        let mut game = dated_game(slug, title, day, &["pc"], hypes);
        game.reviews = vec![bare_review(
            "Worth a look.",
            &format!("https://www.ign.com/articles/{slug}-review"),
            &[],
        )];
        game.review_count = 1;
        game.agg_score = Some(80.0);
        game.simple_mean = Some(80.0);
        game
    }

    #[test]
    fn recently_released_lists_reviewed_games_from_the_last_thirty_days() {
        let today = today_ordinal();
        let newest = reviewed_dated("silver-palace", "Silver Palace", &iso_day(today - 2), 10);
        let same_day_low = reviewed_dated("stage-tour", "Stage Tour", &iso_day(today - 6), 5);
        let same_day_high = reviewed_dated(
            "layton",
            "Professor Layton and the New World of Steam",
            &iso_day(today - 6),
            40,
        );
        let older_window = reviewed_dated("old-edge", "Old Edge", &iso_day(today - 30), 1);
        let too_old = reviewed_dated("too-old", "Too Old", &iso_day(today - 31), 90);
        let future = reviewed_dated("coming-soon", "Coming Soon", &iso_day(today + 3), 90);
        let mut unreviewed = dated_game("unreviewed", "Unreviewed Hit", &iso_day(today - 1), &["pc"], 900);
        unreviewed.review_count = 0;
        let mut junk = reviewed_dated("bundle", "Hero Bundle", &iso_day(today - 1), 80);
        junk.title = "Hero Bundle".into();
        let mut vague = reviewed_dated("vague", "Vague Date", &iso_day(today - 1), 20);
        vague.released_on = Some("2026".into());

        let html = recently_released_section(&[
            newest,
            same_day_low,
            same_day_high,
            older_window,
            too_old,
            future,
            unreviewed,
            junk,
            vague,
        ]);
        assert!(html.contains("<h2>Recently released</h2>"), "{html}");
        let silver = html.find("Silver Palace").expect("newest dated game");
        let layton = html.find("Professor Layton").expect("same-day hype tie-break");
        let stage = html.find("Stage Tour").expect("same-day lower hype");
        let edge = html.find("Old Edge").expect("day 30 is still recent");
        assert!(silver < layton && layton < stage && stage < edge, "{html}");
        assert!(!html.contains("Too Old"), "{html}");
        assert!(!html.contains("Coming Soon"), "{html}");
        assert!(!html.contains("Unreviewed Hit"), "{html}");
        assert!(!html.contains("Hero Bundle"), "{html}");
        assert!(!html.contains("Vague Date"), "{html}");
        assert!(html.contains("/game/silver-palace/"), "{html}");
        assert_eq!(html.matches("class=\"release-row\"").count(), 4, "{html}");
    }

    #[test]
    fn recently_released_caps_at_eight_and_hides_when_empty() {
        let today = today_ordinal();
        let games: Vec<GameView> = (0..9)
            .map(|index| {
                reviewed_dated(
                    &format!("recent-{index}"),
                    &format!("Recent {index}"),
                    &iso_day(today - index),
                    10 - index,
                )
            })
            .collect();
        let html = recently_released_section(&games);
        assert_eq!(html.matches("class=\"release-row\"").count(), 8, "{html}");
        assert!(html.contains("Recent 0"), "{html}");
        assert!(!html.contains("Recent 8"), "{html}");

        let stale = reviewed_dated("stale", "Stale Title", &iso_day(today - 40), 5);
        assert!(recently_released_section(&[stale]).is_empty());
    }

    #[test]
    fn recently_released_renders_on_homepage_page_one_only() {
        let today = today_ordinal();
        let game = reviewed_dated("silver-palace", "Silver Palace", &iso_day(today - 2), 10);
        let filters = GameFilters {
            platform: "all".into(),
            year: "all".into(),
            min_reviews: 0,
        };
        let page_one = game_list(
            std::slice::from_ref(&game),
            "score",
            &filters,
            &[],
            &[],
            1,
            1,
            1,
            1,
            Some(std::slice::from_ref(&game)),
            None,
        );
        let page_two = game_list(
            std::slice::from_ref(&game),
            "score",
            &filters,
            &[],
            &[],
            1,
            1,
            2,
            2,
            Some(std::slice::from_ref(&game)),
            None,
        );
        assert!(page_one.contains("Recently released"), "{page_one}");
        assert!(page_one.contains("data-sort=\"score\" aria-current=\"true\""), "{page_one}");
        assert!(!page_two.contains("Recently released"), "{page_two}");
        assert!(!page_two.contains("recently-released"), "{page_two}");
    }

    fn dated_review(
        outlet_slug: &str,
        outlet_name: &str,
        game_slug: &str,
        game_title: &str,
        day: &str,
        raw: f64,
        scale: f64,
    ) -> RecentReviewView {
        RecentReviewView {
            outlet_slug: outlet_slug.into(),
            outlet_name: outlet_name.into(),
            game_slug: game_slug.into(),
            game_title: game_title.into(),
            review_count: 1,
            raw_score: Some(raw),
            scale_max: Some(scale),
            raw_score_norm: raw * 100.0 / scale,
            reviewed_on: day.into(),
            review_url: None,
        }
    }

    #[test]
    fn recently_reviewed_lists_dated_reviews_newest_first() {
        let html = recently_reviewed_section(&[
            dated_review(
                "push-square",
                "Push Square",
                "silver-palace",
                "Silver Palace",
                "2026-12-22",
                7.0,
                10.0,
            ),
            dated_review(
                "eurogamer",
                "Eurogamer",
                "world-of-warcraft-forever",
                "World of Warcraft: Forever",
                "2026-12-22",
                4.0,
                5.0,
            ),
            dated_review("ign", "IGN", "bioshock-infinite", "BioShock Infinite", "not-a-date", 9.4, 10.0),
        ]);
        assert!(html.contains("<h2>Recently reviewed</h2>"), "{html}");
        let silver = html.find("Silver Palace").expect("silver palace");
        let wow = html.find("World of Warcraft: Forever").expect("wow");
        assert!(silver < wow, "{html}");
        assert!(html.contains("href=\"/game/silver-palace/\""), "{html}");
        assert!(html.contains("href=\"/outlet/push-square/\""), "{html}");
        assert!(
            html.contains("<time datetime=\"2026-12-22\">Dec 22, 2026</time>"),
            "{html}"
        );
        assert!(html.contains("7/10"), "{html}");
        assert!(!html.contains("BioShock Infinite"), "{html}");
        assert!(recently_reviewed_section(&[]).is_empty());
    }

    #[test]
    fn recently_reviewed_renders_on_homepage_page_one_only() {
        let game = bare_game("silver-palace", "Silver Palace", 2026, &["pc"], Some(75.0));
        let review = dated_review(
            "push-square",
            "Push Square",
            "silver-palace",
            "Silver Palace",
            "2026-12-22",
            7.0,
            10.0,
        );
        let filters = GameFilters {
            platform: "all".into(),
            year: "all".into(),
            min_reviews: 0,
        };
        let page_one = game_list(
            std::slice::from_ref(&game),
            "score",
            &filters,
            &[],
            &[],
            1,
            1,
            1,
            1,
            None,
            Some(std::slice::from_ref(&review)),
        );
        let page_two = game_list(
            std::slice::from_ref(&game),
            "score",
            &filters,
            &[],
            &[],
            1,
            1,
            2,
            2,
            None,
            Some(std::slice::from_ref(&review)),
        );
        assert!(page_one.contains("Recently reviewed"), "{page_one}");
        assert!(!page_two.contains("Recently reviewed"), "{page_two}");
        assert!(!page_two.contains("recently-reviewed"), "{page_two}");
    }

    #[test]
    fn recent_dated_reviews_caps_two_per_game() {
        let Ok(db) = crate::db::Database::open("sourcecritic.db") else {
            return;
        };
        let reviews = db
            .recent_dated_reviews(RECENTLY_REVIEWED_CAP, RECENTLY_REVIEWED_PER_GAME)
            .expect("recent reviews");
        assert!(!reviews.is_empty(), "local db should have dated reviews");
        assert!(reviews.len() <= RECENTLY_REVIEWED_CAP);
        let mut counts = std::collections::HashMap::<&str, usize>::new();
        for review in &reviews {
            assert!(ordinal_date(&review.reviewed_on).is_some(), "{}", review.reviewed_on);
            *counts.entry(review.game_slug.as_str()).or_insert(0) += 1;
        }
        assert!(counts.values().all(|count| *count <= RECENTLY_REVIEWED_PER_GAME));
        for pair in reviews.windows(2) {
            assert!(pair[0].reviewed_on >= pair[1].reviewed_on);
        }
        let html = recently_reviewed_section(&reviews);
        assert!(html.contains("Recently reviewed"), "{html}");
        assert!(
            html.contains("Silver Palace") || html.contains("World of Warcraft: Forever"),
            "{html}"
        );
    }

    #[test]
    fn rss_feed_merges_releases_and_dated_reviews() {
        let today = ordinal_date("2026-12-27").unwrap();
        let mut silver = bare_game("silver-palace", "Silver Palace", 2026, &["pc"], Some(75.0));
        silver.released_on = Some("2026-12-14".into());
        silver.review_count = 1;
        let mut future = bare_game("upcoming", "Upcoming Game", 2027, &["pc"], Some(80.0));
        future.released_on = Some("2027-01-10".into());
        future.review_count = 2;
        let mut vague = bare_game("vague", "Vague Year", 2026, &["pc"], Some(70.0));
        vague.released_on = Some("2026".into());
        vague.review_count = 3;
        let mut empty = bare_game("draft", "Draft Game", 2026, &["pc"], None);
        empty.released_on = Some("2026-12-20".into());
        empty.review_count = 0;
        let mut amp = bare_game("r-and-c", "Ratchet & Clank", 2026, &["ps5"], Some(88.0));
        amp.released_on = Some("2026-12-10".into());
        amp.review_count = 4;
        let mut review = dated_review(
            "push-square",
            "Push Square",
            "silver-palace",
            "Silver Palace",
            "2026-12-22",
            7.0,
            10.0,
        );
        review.review_url = Some("https://www.pushsquare.com/reviews/ps5/silver-palace".into());
        let xml = rss_feed_xml(
            &[silver, future, vague, empty, amp],
            &[review],
            today,
        );
        assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"), "{xml}");
        assert!(xml.contains("<rss version=\"2.0\">"), "{xml}");
        assert!(xml.contains("<title>SourceCritic</title>"), "{xml}");
        assert!(xml.contains("<link>https://sourcecritic.com/</link>"), "{xml}");
        assert!(
            xml.contains("<lastBuildDate>Tue, 22 Dec 2026 00:00:00 GMT</lastBuildDate>"),
            "{xml}"
        );
        assert!(
            xml.contains("<title>Push Square reviewed Silver Palace: 7/10</title>"),
            "{xml}"
        );
        assert!(
            xml.contains("<guid isPermaLink=\"false\">https://www.pushsquare.com/reviews/ps5/silver-palace</guid>"),
            "{xml}"
        );
        assert!(
            xml.contains("<title>Released: Silver Palace (Dec 14, 2026)</title>"),
            "{xml}"
        );
        assert!(
            xml.contains("<title>Released: Ratchet &amp; Clank (Dec 10, 2026)</title>"),
            "{xml}"
        );
        assert!(xml.contains("<link>https://sourcecritic.com/game/silver-palace/</link>"), "{xml}");
        assert!(!xml.contains("Upcoming Game"), "{xml}");
        assert!(!xml.contains("Vague Year"), "{xml}");
        assert!(!xml.contains("Draft Game"), "{xml}");
        let review_at = xml.find("Push Square reviewed").expect("review item");
        let silver_at = xml.find("Released: Silver Palace").expect("release item");
        let ratchet_at = xml.find("Released: Ratchet").expect("older release");
        assert!(review_at < silver_at && silver_at < ratchet_at, "{xml}");
    }

    #[test]
    fn rss_feed_keeps_the_latest_fifty_items() {
        let today = ordinal_date("2026-12-27").unwrap();
        let mut games = Vec::new();
        for index in 0..40 {
            let day = format!("2026-11-{:02}", (index % 28) + 1);
            let mut game = bare_game(
                &format!("game-{index}"),
                &format!("Game {index}"),
                2026,
                &["pc"],
                Some(70.0),
            );
            game.released_on = Some(day);
            game.review_count = 1;
            games.push(game);
        }
        let reviews: Vec<RecentReviewView> = (0..20)
            .map(|index| {
                dated_review(
                    "ign",
                    "IGN",
                    &format!("game-{index}"),
                    &format!("Game {index}"),
                    "2026-12-22",
                    8.0,
                    10.0,
                )
            })
            .collect();
        let xml = rss_feed_xml(&games, &reviews, today);
        assert_eq!(xml.matches("<item>").count(), 50, "{xml}");
        assert_eq!(xml.matches("IGN reviewed").count(), 20, "{xml}");
    }

    #[test]
    fn shared_head_advertises_the_rss_feed() {
        let html = document(
            Section::Games,
            "SourceCritic",
            "<p>Home</p>",
            Some("/"),
            &Seo::default(),
        );
        assert!(
            html.0.contains(
                "<link rel=\"alternate\" type=\"application/rss+xml\" title=\"SourceCritic\" href=\"https://sourcecritic.com/feed.xml\">"
            ),
            "{}",
            html.0
        );
    }

    #[test]
    fn live_rss_feed_lists_recent_releases_and_reviews() {
        let Ok(db) = crate::db::Database::open("sourcecritic.db") else {
            return;
        };
        let xml = build_rss_feed(&db).expect("rss feed");
        assert!(xml.contains("<rss version=\"2.0\">"), "{xml}");
        assert!(xml.matches("<item>").count() <= RSS_FEED_CAP);
        assert!(
            xml.contains("Released: Silver Palace (Dec 14, 2026)")
                || xml.contains("Push Square reviewed Silver Palace"),
            "{xml}"
        );
    }

    fn dated_game(slug: &str, title: &str, day: &str, platforms: &[&str], hypes: i64) -> GameView {
        let mut game = bare_game(slug, title, 2026, platforms, None);
        game.released_on = Some(day.into());
        game.hypes = hypes;
        game.review_count = 0;
        game.reviews.clear();
        game
    }

    #[test]
    fn release_calendar_keeps_reviewed_games_and_drops_junk() {
        let monday = days_from_civil(2026, 12, 7);
        let sunday = monday + 6;
        let day = "2026-12-08";
        let mut reviewed = dated_game("thin", "Thin Title", day, &["pc"], 0);
        reviewed.reviews = vec![bare_review(
            "Worth a look.",
            "https://www.ign.com/articles/thin-title-review",
            &[],
        )];
        reviewed.review_count = 1;
        let mut aggregator = dated_game("users", "User Score Only", day, &["pc"], 0);
        aggregator.reviews = vec![bare_review(
            "Loved it.",
            "https://www.metacritic.com/game/user-score-only/",
            &[],
        )];
        aggregator.reviews[0].outlet_slug = "metacritic-users".into();
        aggregator.review_count = 1;
        let mut port = dated_game("palia", "Palia", "2023-12-14", &["switch-2"], 400);
        port.platform_releases = vec![("switch-2".into(), day.into())];
        port.reviews = vec![bare_review(
            "Still cozy.",
            "https://www.ign.com/articles/palia-review",
            &[],
        )];
        port.review_count = 1;
        let games = vec![
            reviewed,
            aggregator,
            dated_game("indie", "Polish Pierogi Simulator", day, &["pc"], 0),
            dated_game("drill", "Desktop Drill", day, &["pc"], 1),
            dated_game("null", "Null", day, &["pc"], 50),
            dated_game("blank", "   ", day, &["pc"], 50),
            dated_game("bundle", "Power Racing Bundle 4", day, &["switch"], 80),
            dated_game("demo", "Citystate Demo", day, &["pc"], 40),
            dated_game("dlc", "Layton Season Pass", day, &["switch"], 30),
            dated_game("ost", "Guns of Eschaton Soundtrack", day, &["pc"], 20),
            dated_game("pack", "EchoMon: Pack & Stack", day, &["pc"], 9),
            dated_game("backpack", "Backpack Alchemist", day, &["pc"], 6),
            dated_game("major", "Mouse Work", day, &["switch-2"], 2),
            dated_game("quiet", "Hakuoki Side Story", day, &["switch"], 1),
            dated_game("pc-hit", "Replaced", day, &["android"], 5),
            port,
        ];
        assert!(release_title_is_junk("Null"));
        assert!(release_title_is_junk("  "));
        assert!(!release_title_is_junk("Null Vector"));
        assert!(!release_title_is_junk("Backpack Alchemist"));
        assert!(!release_title_is_junk("The Wolf Among Us Remastered"));
        let (out, _) = release_week_sections(&games, monday, sunday);
        let titles: Vec<&str> = out.iter().map(|game| game.title.as_str()).collect();
        assert_eq!(
            titles,
            vec![
                "Thin Title",
                "Backpack Alchemist",
                "Replaced",
                "Mouse Work",
            ],
            "{titles:?}"
        );
        assert!(withhold_page(&games[4]).is_some(), "junk still follows the game-page rule");
        let indexed = bare_game("bundle-scored", "Power Racing Bundle 4", 2026, &["switch"], Some(80.0));
        assert!(withhold_page(&indexed).is_none());
        assert!(!release_calendar_game(&indexed));
    }

    #[test]
    fn approximate_release_text_stays_off_the_week_lists() {
        let monday = days_from_civil(2026, 12, 7);
        let sunday = monday + 6;
        let mut soon = dated_game("silver", "Silver Palace", "2026-12-14", &["pc"], 20);
        soon.release_year = Some(2026);
        let mut vague = dated_game("mudang", "Mudang Two Hearts", "2026-12-14", &["pc"], 40);
        vague.released_on = None;
        vague.release_approx = Some("2026".into());
        vague.platform_release_approx = vec![("pc".into(), "2026".into())];
        vague.review_count = 1;
        vague.reviews = vec![bare_review(
            "Waiting on a day.",
            "https://www.ign.com/articles/mudang-review",
            &[],
        )];
        let games = [soon, vague.clone()];
        let (out, coming) = release_week_sections(&games, monday, sunday);
        assert!(out.iter().all(|game| game.title != "Mudang Two Hearts"));
        assert!(coming.iter().any(|game| game.title == "Silver Palace"));
        assert!(coming.iter().all(|game| game.title != "Mudang Two Hearts"));
        let catalog = BestCatalog {
            hubs: BTreeSet::new(),
            years: BTreeSet::new(),
        };
        let slugs = BTreeMap::new();
        let ctx = PageCtx {
            games: std::slice::from_ref(&vague),
            catalog: &catalog,
            slugs: &slugs,
        };
        let html = game_page(&vague, "name", &ctx);
        assert!(html.contains("2026"), "{html}");
        assert!(!html.contains("Dec 31, 2026"), "{html}");
        assert!(
            html.contains("<p class=\"muted\">2026 · PC</p>"),
            "{html}"
        );
    }

    #[test]
    fn release_window_formats_parse_to_their_precision() {
        assert_eq!(parse_release_window("Q4 2026"), Some((VagueWindow::Season, 2026, 12)));
        assert_eq!(parse_release_window("Jan 2027"), Some((VagueWindow::Month, 2027, 1)));
        assert_eq!(parse_release_window("dec 2026"), Some((VagueWindow::Month, 2026, 12)));
        assert_eq!(parse_release_window("2028"), Some((VagueWindow::Year, 2028, 12)));
        assert_eq!(parse_release_window("2027-05"), Some((VagueWindow::Month, 2027, 5)));
        assert_eq!(parse_release_window("Q5 2027"), None);
        assert_eq!(parse_release_window("Spring 2027"), None);
    }

    #[test]
    fn vague_games_are_grouped_by_announced_precision() {
        let today = days_from_civil(2026, 12, 24);
        let make = |slug: &str, approx: Option<&str>| {
            let mut game = dated_game(slug, slug, "2026-12-14", &["pc"], 20);
            game.released_on = None;
            game.release_approx = approx.map(str::to_string);
            game.review_count = 0;
            game
        };
        assert_eq!(vague_window(&make("a", Some("Q4 2026")), today), Some(VagueWindow::Season));
        assert_eq!(vague_window(&make("b", Some("Jan 2027")), today), Some(VagueWindow::Month));
        assert_eq!(vague_window(&make("c", Some("2028")), today), Some(VagueWindow::Year));
        assert_eq!(vague_window(&make("d", None), today), Some(VagueWindow::Unknown));
        // Window already over and still no day: release-date backlog, not "coming soon".
        assert_eq!(vague_window(&make("e", Some("Nov 2026")), today), None);
        assert_eq!(vague_window(&make("f", Some("2025")), today), None);
    }

    #[test]
    fn released_games_without_a_day_stay_out_of_coming_soon() {
        let today = days_from_civil(2026, 12, 24);
        let mut reviewed = dated_game("rev", "Reviewed Old Game", "2026-12-14", &["pc"], 20);
        reviewed.released_on = None;
        reviewed.release_approx = Some("2028".into());
        reviewed.review_count = 1;
        reviewed.reviews = vec![bare_review(
            "Already out.",
            "https://www.ign.com/articles/reviewed-old-game",
            &[],
        )];
        assert_eq!(vague_window(&reviewed, today), None);
        let groups = release_vague_groups(std::slice::from_ref(&reviewed), today);
        assert!(groups.iter().all(|(_, total, _)| *total == 0));
    }

    #[test]
    fn release_sections_sort_reviewed_first_and_cap_coming_soon() {
        let monday = days_from_civil(2026, 12, 7);
        let sunday = monday + 6;
        let mut reviewed = dated_game("anc", "Ancestors", "2026-12-08", &["ps5"], 15);
        reviewed.reviews = vec![bare_review(
            "A long trip.",
            "https://www.eurogamer.net/ancestors-review",
            &[],
        )];
        reviewed.review_count = 1;
        let mut games = vec![
            dated_game("replaced", "Replaced", "2026-12-08", &["android"], 142),
            reviewed,
        ];
        for index in 0..(RELEASE_COMING_CAP + 5) {
            let mut game = dated_game(
                &format!("soon-{index}"),
                &format!("Soon {index:02}"),
                "2026-12-31",
                &["pc"],
                index as i64 + RELEASE_HYPE_BAR.0,
            );
            game.release_year = Some(2026);
            games.push(game);
        }
        let (out, coming) = release_week_sections(&games, monday, sunday);
        assert_eq!(out.len(), 2, "{:?}", out.iter().map(|game| &game.title).collect::<Vec<_>>());
        assert_eq!(out[0].title, "Ancestors");
        assert_eq!(out[1].title, "Replaced");
        assert_eq!(coming.len(), RELEASE_COMING_CAP);
        assert_eq!(coming[0].hypes, (RELEASE_COMING_CAP + 4) as i64 + RELEASE_HYPE_BAR.0);
        assert!(coming.iter().all(|game| game.title != "Soon 00"));
    }

    #[test]
    fn coming_soon_covers_four_full_weeks_after_sunday() {
        let monday = days_from_civil(2026, 12, 14);
        let sunday = monday + 6;
        let inside = dated_game(
            "to-kill-a-god",
            "To Kill a God",
            "2027-01-12",
            &["pc"],
            RELEASE_HYPE_BAR.0,
        );
        let outside = dated_game(
            "later",
            "Later Release",
            "2027-01-18",
            &["pc"],
            RELEASE_HYPE_BAR.0,
        );
        let games = [inside, outside];
        let (out, coming) = release_week_sections(&games, monday, sunday);
        assert!(out.iter().all(|game| game.slug != "to-kill-a-god"));
        assert!(out.iter().all(|game| game.slug != "later"));
        assert!(coming.iter().any(|game| game.slug == "to-kill-a-god"));
        assert!(coming.iter().all(|game| game.slug != "later"));
    }

    #[test]
    fn release_counts_agree_in_number() {
        fn games(n: usize, prefix: &str) -> Vec<GameView> {
            (0..n)
                .map(|index| {
                    dated_game(
                        &format!("{prefix}-{index}"),
                        &format!("{prefix} {index}"),
                        "2026-12-14",
                        &["pc"],
                        RELEASE_HYPE_BAR.0,
                    )
                })
                .collect()
        }
        let intro = |out_n: usize, coming_n: usize| {
            let out_games = games(out_n, "out");
            let coming_games = games(coming_n, "coming");
            let out: Vec<&GameView> = out_games.iter().collect();
            let coming: Vec<&GameView> = coming_games.iter().collect();
            release_intro(&out, &coming, "Dec 14–20, 2026")
        };

        let one_out = intro(1, 0);
        assert!(one_out.contains("lists 1 game with"), "{one_out}");
        assert!(
            one_out.contains("0 additional games have release dates"),
            "{one_out}"
        );
        assert!(!one_out.contains("1 games"), "{one_out}");

        let one_coming = intro(0, 1);
        assert!(
            one_coming.contains(
                "1 additional game has a release date in the following four weeks and is listed under coming soon."
            ),
            "{one_coming}"
        );
        assert!(!one_coming.contains("1 additional games"), "{one_coming}");
        assert!(!one_coming.contains("1 additional game have"), "{one_coming}");

        let many = intro(2, 3);
        assert!(many.contains("lists 2 games"), "{many}");
        assert!(many.contains("3 additional games have release dates"), "{many}");

        let none = intro(0, 0);
        assert!(none.contains("lists 0 games"), "{none}");
        assert!(none.contains("0 additional games have"), "{none}");

        let solo = dated_game(
            "solo",
            "Solo Release",
            "2020-06-15",
            &["pc"],
            RELEASE_HYPE_BAR.0,
        );
        let pages = release_pages(std::slice::from_ref(&solo));
        let html = pages
            .iter()
            .find(|(_, html)| html.contains("content=\"1 game out"))
            .map(|(_, html)| html.as_str())
            .expect("one-game week");
        assert!(html.contains("content=\"1 game out"), "{html}");
    }

    #[test]
    fn iso_week_monday_matches_calendar() {
        let monday = monday_of_iso_week(2026, 49);
        let (y, m, d) = civil_from_days(monday);
        assert_eq!((y, m, d), (2026, 11, 30));
        assert_eq!(weekday_monday0(monday), 0);
        let sunday = monday + 6;
        assert_eq!(iso_year_week(sunday), (2026, 49));
        assert_eq!(iso_year_week(monday), (2026, 49));
        let range = format_week_range(monday, sunday);
        assert!(range.contains("Nov") || range.contains("Dec"));
        assert!(range.contains("2026"));
    }

    #[test]
    fn zero_review_game_is_withheld_even_when_upcoming() {
        let today = days_from_civil(2026, 12, 3);
        let future = "2026-12-20";
        let mut game = bare_game("soon", "Soon", 2026, &["pc"], None);
        game.released_on = Some(future.into());
        game.review_count = 0;
        assert!(is_upcoming_on(Some(future), today));
        assert!(under_review_floor(&game));
        assert!(withhold_page(&game).is_some());
        game.review_count = 1;
        assert!(!under_review_floor(&game));
        assert!(withhold_page(&game).is_none());
    }

    #[test]
    fn one_review_shows_score_with_provisional_label() {
        let mut game = bare_game("thin", "Thin Title", 2026, &["pc"], Some(81.2));
        game.review_count = 1;
        game.released_on = Some("2026-11-20".into());
        game.reviews = vec![bare_review(
            "A solid outing.",
            "https://example.com/thin-review",
            &[],
        )];
        assert!(!under_review_floor(&game));
        assert!(withhold_page(&game).is_none());
        let catalog = BestCatalog {
            hubs: BTreeSet::new(),
            years: BTreeSet::new(),
        };
        let slugs = BTreeMap::new();
        let ctx = PageCtx {
            games: std::slice::from_ref(&game),
            catalog: &catalog,
            slugs: &slugs,
        };
        let html = game_page(&game, "name", &ctx);
        assert!(hero_adjusted_score(&html).is_some(), "{html}");
        assert!(html.contains("provisional score"), "{html}");
        assert!(!html.contains("Reviews coming in"), "{html}");
        let seo = game_seo(&game, "thin");
        assert!(!seo.extra_head.contains("noindex"), "{}", seo.extra_head);
        assert!(game_json_ld(&game, "thin").contains("aggregateRating"));
        assert!(
            release_score_cell(&game).contains("provisional score"),
            "{}",
            release_score_cell(&game)
        );
    }

    #[test]
    fn release_page_title_includes_week_range() {
        let games = Vec::new();
        let pages = release_pages(&games);
        let current = pages
            .into_iter()
            .find(|(path, _)| path == "releases/index.html")
            .expect("current releases page");
        assert!(
            current.1.contains("New game releases this week"),
            "{}",
            current.1
        );
        let monday = monday_of_iso_week(iso_year_week(today_ordinal()).0, iso_year_week(today_ordinal()).1);
        let sunday = monday + 6;
        let range = format_week_range(monday, sunday);
        assert!(
            current.1.contains(&range),
            "expected range {range} in html"
        );
        assert!(
            !has_robots_noindex(&current.1),
            "current /releases/ must stay indexable"
        );
    }

    #[test]
    fn best_year_copy_uses_data_and_avoids_leads_under_three_reviews() {
        let mut a = bare_game("alpha", "Alpha", 2026, &["ps4"], Some(91.0));
        a.review_count = 2;
        a.reviews = vec![
            {
                let mut review = bare_review("A.", "https://ign.com/articles/alpha", &[]);
                review.outlet_slug = "ign".into();
                review.outlet_name = "IGN".into();
                review
            },
            {
                let mut review = bare_review("B.", "https://gamespot.com/reviews/alpha", &[]);
                review.outlet_slug = "gamespot".into();
                review.outlet_name = "GameSpot".into();
                review.raw_score_norm = 90.0;
                review
            },
        ];
        let mut b = bare_game("beta", "Beta", 2026, &["ps4"], Some(88.0));
        b.review_count = 5;
        b.reviews = vec![{
            let mut review = bare_review("C.", "https://eurogamer.net/alpha", &[]);
            review.outlet_slug = "eurogamer".into();
            review.outlet_name = "Eurogamer".into();
            review.raw_score_norm = 88.0;
            review
        }];
        let mut c = bare_game("gamma", "Gamma", 2026, &["ps4"], Some(85.0));
        c.review_count = 12;
        let games = [&a, &b, &c];
        let (html, meta) = best_year_copy("PlayStation 4", "ps4", 2026, &games);
        assert!(html.contains("3 games"), "{html}");
        assert!(html.contains("highest-scored so far"), "{html}");
        assert!(!html.contains("leads"), "{html}");
        assert!(html.contains("Beta, 88 from 5 reviews"), "{html}");
        assert!(!html.contains("The top three overall are"), "{html}");
        assert!(html.contains("href=\"/score/\""), "{html}");
        assert!(meta.chars().count() < 160, "{meta}");
        assert!(meta.contains("Alpha"), "{meta}");
        assert_eq!(best_copy_variant("ps4", 2026), best_copy_variant("ps4", 2026));
        assert_ne!(best_copy_variant("ps4", 2026), best_copy_variant("pc", 2025));
        // Variant 3 (pc/2025) must use "Next are", not repeat the leader in a top-three list.
        assert_eq!(best_copy_variant("pc", 2025), 3);
        let (pc_html, _) = best_year_copy("PC", "pc", 2025, &games);
        assert!(pc_html.contains("Next are"), "{pc_html}");
        assert!(!pc_html.contains("The top three overall are"), "{pc_html}");
        assert_eq!(pc_html.matches("Alpha").count(), 1, "{pc_html}");
    }

    #[test]
    fn best_year_copy_short_form_under_three_games() {
        let mut game = bare_game("solo", "Solo", 2002, &["gamecube"], Some(90.0));
        game.review_count = 8;
        let (html, meta) = best_year_copy("GameCube", "gamecube", 2002, &[&game]);
        assert!(html.contains("1 game"), "{html}");
        assert!(html.contains("8 reviews"), "{html}");
        assert!(meta.contains("Solo"), "{meta}");
        assert!(meta.chars().count() < 160, "{meta}");
    }

    #[test]
    #[ignore = "local catalog samples for /best/ copy review"]
    fn print_best_year_copy_samples() {
        let db = crate::db::Database::open("sourcecritic.db").expect("db");
        let mut games = db.list_games().expect("games");
        games.retain(|game| withhold_page(game).is_none());
        for (key, year, label) in [
            ("ps4", 2026, "PlayStation 4"),
            ("pc", 2025, "PC"),
            ("gamecube", 2002, "GameCube"),
        ] {
            let mut picked = scored_on(&games, key, year);
            picked.truncate(25);
            let (html, meta) = best_year_copy(label, key, year, &picked);
            let plain = html
                .replace("<p class=\"lead\">", "")
                .replace("<p>", "")
                .replace("</p>", "\n")
                .replace("<a href=\"/score/\">", "")
                .replace("</a>", "");
            let words = plain.split_whitespace().count();
            eprintln!(
                "==== /best/{key}/{year}/ games={} words={} meta_len={}\nMETA: {meta}\n{plain}",
                picked.len(),
                words,
                meta.chars().count()
            );
            assert!((80..=160).contains(&words), "{words} {plain}");
            assert!(meta.chars().count() < 160, "{meta}");
        }
    }

    #[test]
    fn release_week_live_window_keeps_recent_and_future() {
        let current = (2026, 51);
        assert!(release_week_is_live(2026, 51, current, false));
        assert!(release_week_is_live(2026, 43, current, false));
        assert!(!release_week_is_live(2026, 42, current, false));
        assert!(!release_week_is_live(2024, 12, current, true));
        // ISO year wrap: w52 and next year's w01 are future relative to w51.
        assert!(release_week_is_live(2026, 52, current, true));
        assert!(release_week_is_live(2027, 1, current, true));
        assert!(!release_week_is_live(2026, 52, current, false));
        assert!(!release_week_is_live(2027, 1, current, false));
        assert!(has_robots_noindex(
            &format!("<head>{}</head>", release_archive_robots_meta())
        ));
        assert!(has_robots_noindex(
            "<meta name=\"robots\" content=\"noindex\">"
        ));
        assert!(!has_robots_noindex("<meta name=\"description\" content=\"x\">"));
    }

    #[test]
    fn empty_future_weeks_are_noindex_while_populated_future_weeks_stay_indexable() {
        // Below RELEASE_HYPE_BAR and no outlet review → empty "Out this week",
        // so the future week must be noindex,follow even though a game is dated in it.
        let mut thin = bare_game("thin-dated", "Thin Dated", 2027, &["pc"], None);
        thin.released_on = Some("2027-02-09".into());
        thin.hypes = 0;
        thin.review_count = 0;
        // Calendar-eligible title a week later so w06 is still generated
        // via Coming soon, while w07 actually renders a game in "Out this week".
        let mut soon = bare_game("soon-hype", "Soon Hype", 2027, &["pc"], None);
        soon.released_on = Some("2027-02-16".into());
        soon.hypes = RELEASE_HYPE_BAR.0;
        soon.review_count = 0;
        let pages = release_pages(&[thin, soon]);
        let (_, empty_html) = pages
            .iter()
            .find(|(path, _)| path == "releases/2027-w06/index.html")
            .expect("2027-w06 page generated via Coming soon");
        assert!(
            empty_html.contains(release_archive_robots_meta()),
            "empty future week must be noindex,follow: {empty_html}"
        );
        assert!(has_robots_noindex(empty_html));
        assert!(
            empty_html.contains("No catalog games are dated in this window"),
            "empty future week has 0 rendered games"
        );
        let (_, populated_html) = pages
            .iter()
            .find(|(path, _)| path == "releases/2027-w07/index.html")
            .expect("2027-w07 page with rendered release");
        assert!(
            !has_robots_noindex(populated_html),
            "future week with rendered games must stay indexable: {populated_html}"
        );
    }

    #[test]
    fn old_release_weeks_are_noindex_follow() {
        let mut game = bare_game("archive-title", "Archive Title", 2024, &["pc"], Some(80.0));
        game.released_on = Some("2024-03-12".into());
        game.hypes = 500;
        let pages = release_pages(&[game]);
        let (_, html) = pages
            .iter()
            .find(|(path, _)| path == "releases/2024-w11/index.html")
            .expect("2024 week page");
        assert!(
            html.contains(release_archive_robots_meta()),
            "old week must be noindex,follow: {html}"
        );
        assert!(html.contains("Release archive"), "{html}");
        let (_, current) = pages
            .iter()
            .find(|(path, _)| path == "releases/index.html")
            .expect("current releases page");
        assert!(!has_robots_noindex(current));
    }

    #[test]
    fn recent_releases_list_from_one_review() {
        let today = days_from_civil(2026, 11, 26);
        assert!(passes_min_on(4, Some("2026-11-10"), today, 10));
        assert!(passes_min_on(1, Some("2026-11-10"), today, 10));
        assert!(!passes_min_on(0, Some("2026-11-10"), today, 10));
        assert!(!passes_min_on(9, Some("2004-04-01"), today, 10));
        assert!(passes_min_on(10, Some("2004-04-01"), today, 10));
        assert!(passes_min_on(5, Some("2004-04-01"), today, 0));
        assert_eq!(DEFAULT_MIN_REVIEWS, 0);
        let filters = GameFilters {
            platform: "all".into(),
            year: "all".into(),
            min_reviews: DEFAULT_MIN_REVIEWS,
        };
        let html = browse_controls(&filters, &[], &[], "score");
        assert!(html.contains("value=\"0\" selected>Any</option>"), "{html}");
        assert!(!filters_are_active(&filters));
        assert!(is_hub_url("https://easyallies.com"));
        assert!(is_hub_url("https://www.ign.com/xbox"));
        assert!(is_hub_url("https://www.ign.com/playstation"));
        assert!(!is_hub_url("https://www.ign.com/articles/bioshock-review"));
        assert!(!is_hub_url("https://ztgd.com/the-legend-of-zelda-breath-of-the-wild/review"));
        assert!(is_hub_url("https://www.cubed3.com/games/reviews"));
    }

    #[test]
    fn listing_badge_is_printed_once() {
        let mut game = bare_game("far-far-west", "Far Far West", 2024, &["pc"], Some(70.0));
        game.review_count = 4;
        let filters = GameFilters {
            platform: "all".into(),
            year: "all".into(),
            min_reviews: 0,
        };
        let html = game_list(&[game], "score", &filters, &[], &[], 1, 1, 1, 1, None, None);
        assert_eq!(html.matches("provisional score").count(), 1, "{html}");
        assert!(
            html.contains("</small><span class=\"provisional\">provisional score</span>"),
            "{html}"
        );
        assert!(
            !html.contains("</span> <span class=\"provisional\">"),
            "{html}"
        );
    }

    #[test]
    fn mojibake_fails_the_build() {
        let files = vec![(
            "game/tiny-tinas-wonderlands/index.html".to_string(),
            "<p>clichÃ©d</p>".to_string(),
        )];
        let error = audit_pages(&files).unwrap_err();
        assert!(error.contains("mojibake"), "{error}");
    }

    #[test]
    fn hero_score_parser_reads_data_score_or_no_score_yet() {
        let scored = r#"<span class="score-hero-value score-compact" id="score-hero-value" data-score="90.8"><span class="whole">91</span></span>
<span id="score-hero-meta" data-mean="94" data-count="18">Simple mean 94 · 18 reviews</span>"#;
        assert_eq!(hero_adjusted_score(scored), Some(90.8));
        let empty = r#"<span class="score-hero-value score-compact" id="score-hero-value">No score yet</span>
<span id="score-hero-meta" data-mean="0" data-count="0">No scored reviews yet</span>"#;
        assert_eq!(hero_adjusted_score(empty), None);
    }

    #[test]
    fn audit_rejects_a_zero_hero_when_reviews_are_listed() {
        let html = r#"<div class="review"></div>
<span class="score-hero-value score-compact" id="score-hero-value" data-score="0"><span class="whole">0</span></span>
<span id="score-hero-meta" data-mean="80" data-count="1">Simple mean 80 · 1 review</span>
{"@type":"AggregateRating","ratingCount":1}"#;
        let error = audit_pages(&[("game/dud/index.html".into(), html.into())]).unwrap_err();
        assert!(error.contains("adjusted score is 0"), "{error}");
    }

    #[test]
    fn missing_adjusted_score_shows_no_score_yet_without_aggregate_rating() {
        let mut game = bare_game("orphan", "Orphan", 2020, &["PC"], None);
        game.reviews = vec![bare_review(
            "A solid outing.",
            "https://example.com/orphan-review",
            &[],
        )];
        let catalog = BestCatalog {
            hubs: BTreeSet::new(),
            years: BTreeSet::new(),
        };
        let slugs = BTreeMap::new();
        let ctx = PageCtx {
            games: std::slice::from_ref(&game),
            catalog: &catalog,
            slugs: &slugs,
        };
        let html = game_page(&game, "name", &ctx);
        assert!(html.contains(">No score yet<"), "{html}");
        assert_eq!(hero_adjusted_score(&html), None);
        let ld = game_json_ld(&game, "orphan");
        assert!(!ld.contains("aggregateRating"), "{ld}");
    }

    #[test]
    fn game_page_shows_full_release_day_when_known() {
        let mut dated = bare_game(
            "grand-theft-auto-vi",
            "Grand Theft Auto VI",
            2026,
            &["PlayStation 5", "Xbox Series X/S"],
            Some(97.0),
        );
        dated.released_on = Some("2026-11-19".into());
        let mut year_only = bare_game(
            "baldurs-gate-3",
            "Baldur's Gate 3",
            2023,
            &["PC", "PlayStation 5", "Xbox Series X/S"],
            Some(96.0),
        );
        year_only.released_on = None;
        let catalog = BestCatalog {
            hubs: BTreeSet::new(),
            years: BTreeSet::new(),
        };
        let slugs = BTreeMap::new();
        let dated_ctx = PageCtx {
            games: std::slice::from_ref(&dated),
            catalog: &catalog,
            slugs: &slugs,
        };
        let dated_html = game_page(&dated, "name", &dated_ctx);
        assert!(
            dated_html.contains("Nov 19, 2026 · PlayStation 5, Xbox Series X/S"),
            "{dated_html}"
        );
        assert!(
            !dated_html.contains(">2026 · PlayStation 5, Xbox Series X/S<"),
            "{dated_html}"
        );
        let dated_ld = game_json_ld(&dated, "grand-theft-auto-vi");
        assert!(
            dated_ld.contains("\"datePublished\":\"2026-11-19\""),
            "{dated_ld}"
        );

        let year_ctx = PageCtx {
            games: std::slice::from_ref(&year_only),
            catalog: &catalog,
            slugs: &slugs,
        };
        let year_html = game_page(&year_only, "name", &year_ctx);
        assert!(
            year_html.contains("2023 · PC, PlayStation 5, Xbox Series X/S"),
            "{year_html}"
        );
        let year_ld = game_json_ld(&year_only, "baldurs-gate-3");
        assert!(year_ld.contains("\"datePublished\":\"2023\""), "{year_ld}");
        assert!(!year_ld.contains("\"datePublished\":\"2023-"), "{year_ld}");
    }

    #[test]
    fn game_page_shows_review_dates_authors_and_newest_sort() {
        assert_eq!(normalize_review_sort(Some("newest")), "newest");
        let mut game = bare_game("silver-palace", "Silver Palace", 2026, &["pc"], Some(75.0));
        let mut dated = bare_review(
            "A stylish detective RPG.",
            "https://www.ign.com/articles/silver-palace-review",
            &[],
        );
        dated.outlet_slug = "push-square".into();
        dated.outlet_name = "Push Square".into();
        dated.reviewed_on = Some("2026-12-22".into());
        dated.reviewer = Some("Sammy Barker".into());
        let mut older = bare_review(
            "Worth a look.",
            "https://www.eurogamer.net/silver-palace-review",
            &[],
        );
        older.outlet_slug = "eurogamer".into();
        older.outlet_name = "Eurogamer".into();
        older.reviewed_on = Some("2026-12-10".into());
        let mut undated = bare_review(
            "No date stored.",
            "https://www.gamespot.com/reviews/silver-palace-review/",
            &[],
        );
        undated.outlet_slug = "gamespot".into();
        undated.outlet_name = "GameSpot".into();
        game.reviews = vec![undated, older, dated];
        game.review_count = 3;
        sort_game_reviews(&mut game.reviews, "newest", game.mu_global);
        let outlets: Vec<&str> = game
            .reviews
            .iter()
            .map(|review| review.outlet_name.as_str())
            .collect();
        assert_eq!(outlets, ["Push Square", "Eurogamer", "GameSpot"]);

        let catalog = BestCatalog {
            hubs: BTreeSet::new(),
            years: BTreeSet::new(),
        };
        let slugs = BTreeMap::new();
        let ctx = PageCtx {
            games: std::slice::from_ref(&game),
            catalog: &catalog,
            slugs: &slugs,
        };
        let html = game_page(&game, "newest", &ctx);
        assert!(html.contains("data-sort=\"newest\""), "{html}");
        assert!(html.contains(">Newest</button>"), "{html}");
        assert!(
            html.contains("<time datetime=\"2026-12-22\">Dec 22, 2026</time>"),
            "{html}"
        );
        assert!(html.contains("Sammy Barker"), "{html}");
        assert!(html.contains("data-reviewed=\"2026-12-22\""), "{html}");
        assert!(
            html.contains("<time datetime=\"2026-12-10\">Dec 10, 2026</time>"),
            "{html}"
        );
        let gamespot = html
            .split("<strong><a href=\"/outlet/gamespot/\">GameSpot</a></strong>")
            .nth(1)
            .expect("gamespot row")
            .split("</div>")
            .next()
            .unwrap();
        assert!(!gamespot.contains("<time"), "{gamespot}");
        assert!(!gamespot.contains("Sammy Barker"), "{gamespot}");
        assert!(html.contains("data-reviewed=\"\""), "{html}");
        let push = html.find("Push Square").expect("dated newest row");
        let euro = html.find("Eurogamer").expect("older dated row");
        let spot = html.find("GameSpot").expect("undated row");
        assert!(push < euro && euro < spot, "{html}");
    }

    #[test]
    fn catalog_sort_released_puts_newest_dated_games_first() {
        assert_eq!(normalize_game_sort(Some("released")), "released");
        let mut newest = bare_game("silver-palace", "Silver Palace", 2026, &["pc"], Some(75.0));
        newest.released_on = Some("2026-12-14".into());
        let mut mid = bare_game("stage-tour", "Stage Tour", 2026, &["pc"], Some(80.0));
        mid.released_on = Some("2026-12-10".into());
        let mut undated = bare_game("baldurs-gate-3", "Baldur's Gate 3", 2023, &["pc"], Some(96.0));
        undated.released_on = None;
        let mut vague = bare_game("mudang", "Mudang Two Hearts", 2026, &["pc"], Some(70.0));
        vague.released_on = Some("2026".into());
        let mut games = vec![undated, mid, vague, newest];
        sort_games(&mut games, "released");
        let titles: Vec<&str> = games.iter().map(|game| game.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Silver Palace",
                "Stage Tour",
                "Baldur's Gate 3",
                "Mudang Two Hearts",
            ]
        );
        let bar = game_sort_bar("released");
        assert!(bar.contains("data-sort=\"released\""), "{bar}");
        assert!(bar.contains("Newest release"), "{bar}");
        assert!(
            bar.contains("data-sort=\"released\" aria-current=\"true\""),
            "{bar}"
        );
    }

    #[test]
    fn slugifies_titles() {
        assert_eq!(slugify("Hades II"), "hades-ii");
        assert_eq!(slugify("Ação"), "acao");
        assert_eq!(public_slug("bluey-s-happy-snaps", "Bluey's Happy Snaps"), "blueys-happy-snaps");
        assert_eq!(public_slug("baldurs-gate-3", "Baldur's Gate 3"), "baldurs-gate-3");
        assert_eq!(
            public_slug(
                "dragon-quest-xi-s-echoes-of-an-elusive-age",
                "Dragon Quest XI S: Echoes of an Elusive Age - Definitive Edition"
            ),
            "dragon-quest-xi-s-echoes-of-an-elusive-age"
        );
    }

    #[test]
    fn formats_without_trailing_zeros() {
        assert_eq!(fmt_num(80.0), "80");
        assert_eq!(fmt_num(75.5), "75.5");
    }

    #[test]
    fn review_total_comes_from_the_hero_not_the_script() {
        let html = r#"<script>heroMeta.innerHTML = "Simple mean " + count + " review"</script>
<span id="score-hero-meta" data-mean="80" data-count="11">Simple mean 80 · 11 reviews</span>"#;
        assert_eq!(hero_review_count(html), Some(11));
    }

    #[test]
    fn hover_score_keeps_the_integer_and_the_fraction() {
        let html = score_figure(82.37, "score score-compact", "data-score-display");
        assert!(html.contains(">82<"));
        assert!(html.contains(".37"));
        assert!(html.contains("score-compact"));
        let whole = score_figure(80.0, "score score-compact", "");
        assert!(!whole.contains("frac"));
    }

    #[test]
    fn playstation_slugs_keep_the_brand_spelling() {
        assert_eq!(platform_label(&platform_key("playstation")), "PlayStation");
        assert_eq!(platform_label(&platform_key("playstation-2")), "PlayStation 2");
        assert_eq!(platform_label(&platform_key("playstation-3")), "PlayStation 3");
        assert_eq!(platform_label(&platform_key("playstation-vita")), "PlayStation Vita");
        assert_eq!(platform_label(&platform_key("playstation-5")), "PlayStation 5");
    }

    #[test]
    fn refresh_target_reads_the_meta_url() {
        let html = redirect_page("/best/ps2/");
        assert_eq!(refresh_target(&html).as_deref(), Some("/best/ps2/"));
        assert!(html.contains("name=\"robots\" content=\"noindex\""));
        assert!(html.contains(&format!("rel=\"canonical\" href=\"{SITE_URL}/best/ps2/\"")));
        assert!(refresh_target("<p>no redirect</p>").is_none());
    }

    fn bare_game(slug: &str, title: &str, year: i32, platforms: &[&str], score: Option<f64>) -> GameView {
        GameView {
            slug: slug.into(),
            title: title.into(),
            cover_path: None,
            release_year: Some(year),
            released_on: None,
            platforms: platforms.iter().map(|platform| (*platform).to_string()).collect(),
            platform_years: Vec::new(),
            platform_releases: Vec::new(),
            release_approx: None,
            platform_release_approx: Vec::new(),
            aliases: Vec::new(),
            synopsis: None,
            parent_slug: None,
            agg_score: score,
            simple_mean: score,
            review_count: if score.is_some() { 5 } else { 0 },
            hypes: 0,
            mu_global: 70.0,
            sigma_global: 10.0,
            reviews: Vec::new(),
        }
    }

    #[test]
    fn breadcrumb_urls_are_absolute_and_slashed() {
        let html = breadcrumb(&[
            Crumb::new("Home", "/", false),
            Crumb::new("Best of", "/best/", false),
            Crumb::new("PlayStation 5", "/best/ps5/", true),
        ]);
        assert!(html.contains("aria-label=\"Breadcrumb\""));
        assert!(html.contains("href=\"/best/\""));
        assert!(html.contains(&format!("{SITE_URL}/")));
        assert!(html.contains(&format!("{SITE_URL}/best/")));
        assert!(html.contains(&format!("{SITE_URL}/best/ps5/")));
        assert!(html.contains("\"@type\":\"BreadcrumbList\""));
    }

    #[test]
    fn primary_release_is_the_oldest_hub() {
        let mut early = bare_game("early", "Early", 2018, &["PlayStation 4", "PlayStation 5"], Some(80.0));
        early.platform_years = vec![("ps4".into(), 2018), ("ps5".into(), 2024)];
        let catalog = BestCatalog {
            hubs: ["ps4".to_string(), "ps5".to_string()].into_iter().collect(),
            years: [("ps4".into(), 2018), ("ps5".into(), 2024)].into_iter().collect(),
        };
        assert_eq!(
            primary_release(&early, &catalog).as_ref().map(|(key, year, page)| (key.as_str(), *year, *page)),
            Some(("ps4", 2018, true))
        );
        let multi = bare_game("hades", "Hades", 2020, &["PC", "iOS", "PlayStation 5"], Some(90.0));
        let multi_catalog = BestCatalog {
            hubs: ["pc", "ios", "ps5"].into_iter().map(str::to_string).collect(),
            years: [("pc".into(), 2020), ("ps5".into(), 2020)].into_iter().collect(),
        };
        assert_eq!(
            primary_release(&multi, &multi_catalog).as_ref().map(|(key, year, page)| (key.as_str(), *year, *page)),
            Some(("pc", 2020, true))
        );
        let only_dreamcast = bare_game("dc", "Dream", 2000, &["Dreamcast"], Some(80.0));
        assert!(primary_release(&only_dreamcast, &catalog).is_none());
    }

    #[test]
    fn similar_scores_stay_in_the_year_and_stop_at_six() {
        let mut games = vec![bare_game("self", "Self", 2020, &["PC"], Some(80.0))];
        for index in 0..8 {
            games.push(bare_game(
                &format!("g{index}"),
                &format!("G{index}"),
                2020,
                &["PC"],
                Some(80.0 + index as f64),
            ));
        }
        games.push(bare_game("other-year", "Other", 2019, &["PC"], Some(80.0)));
        games.push(bare_game("unscored", "Unscored", 2020, &["PC"], None));
        let picked = similar_games(&games[0], &games);
        assert_eq!(picked.len(), 6);
        assert_eq!(picked[0].slug, "g0");
        assert!(picked.iter().all(|game| game.release_year == Some(2020)));
        assert!(picked.iter().all(|game| game.slug != "self"));
    }

    #[test]
    fn best_catalog_keeps_thin_years_off_the_list() {
        let mut games = Vec::new();
        for index in 0..4 {
            let mut game = bare_game(&format!("g{index}"), &format!("G{index}"), 2024, &["PlayStation 5"], Some(80.0));
            game.review_count = 5;
            games.push(game);
        }
        let thin = best_catalog(&games);
        assert!(thin.years.is_empty());
        assert!(thin.hubs.contains("ps5"));
        let mut fifth = bare_game("g4", "G4", 2024, &["PlayStation 5"], Some(90.0));
        fifth.review_count = 5;
        games.push(fifth);
        let ready = best_catalog(&games);
        assert!(ready.years.contains(&("ps5".to_string(), 2024)));
    }

    #[test]
    fn best_menu_lists_only_years_with_a_page() {
        let mut games = Vec::new();
        for index in 0..5 {
            let mut game = bare_game(
                &format!("g{index}"),
                &format!("G{index}"),
                2024,
                &["PlayStation 5"],
                Some(80.0),
            );
            game.review_count = 5;
            games.push(game);
        }
        let items = best_nav_items(&games);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].key, "ps5");
        assert_eq!(items[0].years, vec![2024]);
        let html = best_menu_markup(&items, "/best/ps5/2024/");
        assert!(html.contains("class=\"nav-drop\""));
        assert!(html.contains("href=\"/best/ps5/\""));
        assert!(html.contains("href=\"/best/ps5/2024/\" aria-current=\"page\""));
        games.pop();
        let thin_items = best_nav_items(&games);
        assert!(thin_items.is_empty());
        let thin = best_menu_markup(&thin_items, "/");
        assert!(!thin.contains("nav-drop"));
        assert!(thin.contains("href=\"/best/\""));
    }

    #[test]
    fn rating_count_does_not_match_a_longer_number() {
        assert!(has_rating_count("{\"ratingCount\":5}", 5));
        assert!(!has_rating_count("{\"ratingCount\":50}", 5));
        assert!(has_rating_count("{\"ratingCount\":1}", 1));
    }

    #[test]
    fn a_named_port_does_not_keep_the_shorter_platform() {
        assert_eq!(
            mentioned_platforms("This Switch 2 port of Resident Evil 4 holds up."),
            vec!["switch-2".to_string()]
        );
        assert_eq!(
            mentioned_platforms("The PS5 version is the one to play."),
            vec!["ps5".to_string()]
        );
        assert_eq!(
            mentioned_platforms("https://example.com/reviews/playstation-5/hades"),
            vec!["ps5".to_string()]
        );
        assert!(mentioned_platforms("A landmark remake.").is_empty());
    }

    fn bare_review(excerpt: &str, url: &str, platforms: &[&str]) -> ReviewView {
        let review_url = if url.is_empty() {
            None
        } else {
            Some(url.to_string())
        };
        let verifiable = crate::db::review_is_verifiable(review_url.as_deref(), None);
        ReviewView {
            outlet_slug: "ign".into(),
            outlet_name: "IGN".into(),
            raw_score: Some(90.0),
            scale_max: Some(100.0),
            raw_score_norm: 90.0,
            z_score: 0.0,
            excerpt: Some(excerpt.into()),
            review_url,
            archive_url: None,
            verifiable,
            platforms: platforms.iter().map(|platform| (*platform).to_string()).collect(),
            outlet_n: 1,
            mu: 0.0,
            sigma: 0.0,
            mu_prime: 0.0,
            sigma_prime: 0.0,
            reviewed_on: None,
            reviewer: None,
        }
    }

    fn user_reviews_fixture() -> (GameView, GameView) {
        let mut game = bare_game("hollow-knight", "Hollow Knight", 2017, &["pc-microsoft-windows"], Some(86.0));
        let mut first = bare_review("Precise, haunting, and huge.", "https://www.ign.com/articles/hollow-knight-review", &[]);
        first.z_score = 1.2;
        let mut second = bare_review("A modern classic.", "https://www.gamespot.com/reviews/hollow-knight-review/", &[]);
        second.outlet_slug = "gamespot".into();
        second.outlet_name = "GameSpot".into();
        second.z_score = 0.8;
        game.reviews = vec![first, second];
        game.review_count = 2;
        let mut sibling = bare_game("ori", "Ori", 2017, &["pc-microsoft-windows"], Some(85.0));
        sibling.reviews = game.reviews.clone();
        (game, sibling)
    }

    #[test]
    fn expansion_pages_link_to_their_base_game_and_back() {
        let (base, mut dlc) = user_reviews_fixture();
        dlc.parent_slug = Some(base.slug.clone());
        let games = vec![base.clone(), dlc.clone()];
        let catalog = BestCatalog {
            hubs: BTreeSet::new(),
            years: BTreeSet::new(),
        };
        let slugs = BTreeMap::new();
        let ctx = PageCtx {
            games: &games,
            catalog: &catalog,
            slugs: &slugs,
        };
        let dlc_links = expansion_links_html(&dlc, &ctx);
        assert!(dlc_links.contains(&format!("href=\"/game/{}/\"", published_slug(&base, &ctx))), "{dlc_links}");
        let base_links = expansion_links_html(&base, &ctx);
        assert!(base_links.contains(&format!("href=\"/game/{}/\"", published_slug(&dlc, &ctx))), "{base_links}");
    }

    #[test]
    fn user_reviews_section_sits_between_outlet_reviews_and_related() {
        let (game, sibling) = user_reviews_fixture();
        let games = vec![game.clone(), sibling];
        let catalog = BestCatalog {
            hubs: BTreeSet::new(),
            years: BTreeSet::new(),
        };
        let slugs = BTreeMap::new();
        let ctx = PageCtx {
            games: &games,
            catalog: &catalog,
            slugs: &slugs,
        };
        let html = game_page(&game, "name", &ctx);
        assert!(html.contains("id=\"hero-user-score\""), "{html}");
        assert!(html.contains("href=\"#user-reviews\">Write a review</a>"), "{html}");
        assert!(
            html.contains("<span class=\"source-seal\" id=\"source-seal\" hidden>"),
            "{html}"
        );
        assert!(html.contains("role=\"tablist\""), "{html}");
        assert!(html.contains("id=\"tab-critics\""), "{html}");
        assert!(html.contains("Critic reviews <span class=\"tab-count\">(2)</span>"), "{html}");
        assert!(html.contains("id=\"tab-users\""), "{html}");
        let outlet = html
            .find("<section class=\"reviews\" id=\"panel-critics\"")
            .expect("outlet reviews");
        let user = html.find("id=\"user-reviews\"").expect("user reviews");
        let related = html.find("<section class=\"related\">").expect("related section");
        assert!(outlet < user && user < related, "{html}");
        let section = &html[user..related];
        assert!(section.contains("role=\"tabpanel\""), "{section}");
        assert!(section.contains(" hidden "), "{section}");
        assert!(section.contains("data-game-slug=\"hollow-knight\""), "{section}");
        assert!(section.contains("data-critic-score=\"86\""), "{section}");
        assert!(section.contains("data-critic-count=\"2\""), "{section}");
        assert!(
            section.contains("data-game-platforms=\"[{&quot;key&quot;:&quot;pc&quot;,&quot;label&quot;:&quot;PC&quot;}]\""),
            "{section}"
        );
        assert!(section.contains(&format!("data-api-base=\"{USER_REVIEWS_API_BASE}\"")));
        assert!(section.contains(&format!("data-turnstile-sitekey=\"{TURNSTILE_SITE_KEY}\"")));
        assert!(section.contains("User reviews</h2>"));
        assert!(section.contains("Loading user reviews..."));
        // The page audit counts outlet cards and checks internal links.
        assert!(!section.contains("<div class=\"review\""), "{section}");
        assert!(!section.contains("<a "), "{section}");
        assert_eq!(html.matches("<div class=\"review\"").count(), 2);
    }

    #[test]
    fn user_reviews_leave_critic_score_and_json_ld_alone() {
        let (game, _) = user_reviews_fixture();
        let catalog = BestCatalog {
            hubs: BTreeSet::new(),
            years: BTreeSet::new(),
        };
        let slugs = BTreeMap::new();
        let ctx = PageCtx {
            games: std::slice::from_ref(&game),
            catalog: &catalog,
            slugs: &slugs,
        };
        let html = game_page(&game, "name", &ctx);
        assert_eq!(hero_adjusted_score(&html), adjusted_score(&game));
        assert_eq!(hero_review_count(&html), Some(2));
        let ld = game_json_ld(&game, &game.slug);
        assert!(ld.contains("\"ratingCount\":2"), "{ld}");
        for leak in [
            "user-reviews",
            "sourcecritic-api",
            "User reviews",
            "userReview",
            "source-seal",
            "Source Seal",
        ] {
            assert!(!ld.contains(leak), "{leak} in {ld}");
        }
        let seo = game_seo(&game, &game.slug);
        assert_eq!(seo.json_ld, ld);
        assert!(seo.extra_head.contains("<script defer src=\"/assets/user-reviews.js?v="));
        assert!(!seo.extra_head.contains("noindex"));
    }

    #[test]
    fn user_reviews_script_never_injects_raw_html() {
        assert!(!USER_REVIEWS_JS.contains("innerHTML"));
        assert!(!USER_REVIEWS_JS.contains("insertAdjacentHTML"));
        assert!(!USER_REVIEWS_JS.contains("document.write"));
        assert!(USER_REVIEWS_JS.contains("credentials: \"include\""));
        assert!(USER_REVIEWS_JS.contains("challenges.cloudflare.com/turnstile/v0/api.js"));
        assert!(USER_REVIEWS_JS.contains("\"Save changes\""));
        assert!(USER_REVIEWS_JS.contains("\"Edit\""));
        assert!(USER_REVIEWS_JS.contains("(edited)"));
        assert!(USER_REVIEWS_JS.contains("Your review was hidden by a moderator."));
        assert!(USER_REVIEWS_JS.contains("SOURCE_SEAL_MIN_SCORE = 90"));
        assert!(USER_REVIEWS_JS.contains("SOURCE_SEAL_MIN_REVIEWS = 10"));
        assert!(USER_REVIEWS_JS.contains("Source Seal"));
        assert!(CSS.contains(".user-reviews {"));
        assert!(CSS.contains(".ur-edited"));
        assert!(CSS.contains(".source-seal"));
    }

    #[test]
    fn account_page_is_noindex_and_script_is_safe() {
        let html = document(
            Section::Other,
            "Account | SourceCritic",
            &account_page(),
            Some("/account/"),
            &account_seo(),
        )
        .0;
        assert!(html.contains("<meta name=\"robots\" content=\"noindex,follow\">"));
        assert!(has_robots_noindex(&html));
        assert!(html.contains("href=\"/account/\""));
        assert!(html.contains("id=\"account-root\""));
        assert!(html.contains("/assets/account.js?v="));
        assert!(!ACCOUNT_JS.contains("innerHTML"));
        assert!(!ACCOUNT_JS.contains("insertAdjacentHTML"));
        assert!(!ACCOUNT_JS.contains("document.write"));
        assert!(ACCOUNT_JS.contains("credentials: \"include\""));
        assert!(ACCOUNT_JS.contains("/account/me"));
        assert!(ACCOUNT_JS.contains("X-Confirm"));
        assert!(ACCOUNT_JS.contains("Hidden by a moderator."));
    }

    #[test]
    fn a_filtered_review_stays_hidden_despite_the_grid() {
        assert!(CSS.contains(".review[hidden]"));
        assert!(CSS.contains(".unscored[hidden]"));
    }

    fn port_article(html: &str, key: &str) -> String {
        let marker = format!("<article class=\"port-card\" data-port=\"{key}\">");
        let rest = html.split(&marker).nth(1).unwrap_or("");
        rest.split("</article>").next().unwrap_or("").to_string()
    }

    fn review_block(html: &str, url: &str) -> String {
        html.split("<div class=\"review\"")
            .skip(1)
            .find(|block| block.contains(url))
            .unwrap_or("")
            .to_string()
    }

    #[test]
    fn port_scores_follow_only_reviews_that_name_that_port() {
        let mut game = bare_game(
            "thief-remastered",
            "Thief",
            2026,
            &[
                "pc-microsoft-windows",
                "ps5",
                "xbox-series-x-s",
                "switch",
                "switch-2",
            ],
            Some(74.0),
        );
        game.review_count = 3;
        game.mu_global = 70.0;
        game.simple_mean = Some(84.0);
        game.released_on = Some("2026-12-03".into());
        game.platform_releases = vec![
            ("pc".into(), "2026-12-03".into()),
            ("switch-2".into(), "2026-12-03".into()),
        ];
        let mut nintendo = bare_review(
            "",
            "https://www.nintendolife.com/reviews/nintendo-switch-2/thief-the-dark-project-remastered",
            &[],
        );
        nintendo.outlet_slug = "nintendo-life".into();
        nintendo.outlet_name = "Nintendo Life".into();
        nintendo.z_score = -1.0;
        let mut pc_only = bare_review(
            "A faithful remaster.",
            "https://www.pcgamer.com/games/third-person-shooter/thief-review/",
            &[],
        );
        pc_only.outlet_slug = "pc-gamer".into();
        pc_only.outlet_name = "PC Gamer".into();
        pc_only.z_score = 2.2;
        let mut both = bare_review(
            "The PC and PlayStation 5 builds are the ones reviewed here.",
            "https://www.eurogamer.net/thief-the-dark-project-remastered-review",
            &[],
        );
        both.outlet_slug = "eurogamer".into();
        both.outlet_name = "Eurogamer".into();
        game.reviews = vec![nintendo, pc_only, both];
        let catalog = BestCatalog {
            hubs: BTreeSet::new(),
            years: BTreeSet::new(),
        };
        let slugs = BTreeMap::new();
        let ctx = PageCtx {
            games: std::slice::from_ref(&game),
            catalog: &catalog,
            slugs: &slugs,
        };
        let html = game_page(&game, "name", &ctx);
        assert_eq!(hero_adjusted_score(&html), Some(74.0), "{html}");
        assert_eq!(hero_review_count(&html), Some(3), "{html}");
        assert_eq!(html.matches("<div class=\"review\"").count(), 3, "{html}");
        let switch_review = review_block(
            &html,
            "nintendolife.com/reviews/nintendo-switch-2/thief-the-dark-project-remastered",
        );
        assert!(
            switch_review.contains("data-platforms=\"switch-2\""),
            "{switch_review}"
        );
        let pc_review = review_block(&html, "pcgamer.com/games/third-person-shooter/thief-review");
        assert!(pc_review.contains("data-platforms=\"\""), "{pc_review}");
        let shared = review_block(&html, "eurogamer.net/thief-the-dark-project-remastered-review");
        assert!(shared.contains("data-platforms=\"pc ps5\""), "{shared}");
        let switch_2 = port_article(&html, "switch-2");
        assert!(switch_2.contains("Nintendo Switch 2"), "{switch_2}");
        assert!(switch_2.contains("1 review · Released Dec 3, 2026"), "{switch_2}");
        assert!(switch_2.contains(">60<"), "{switch_2}");
        assert!(switch_2.contains("provisional score"), "{switch_2}");
        assert!(switch_2.contains("score-compact"), "{switch_2}");
        let pc = port_article(&html, "pc");
        assert!(pc.contains(">70<"), "{pc}");
        assert!(pc.contains("provisional score"), "{pc}");
        assert!(pc.contains("1 review"), "{pc}");
        let ps5 = port_article(&html, "ps5");
        assert!(ps5.contains(">70<"), "{ps5}");
        assert!(port_article(&html, "switch").contains("No score yet"));
        assert!(port_article(&html, "xbox-series").contains("No score yet"));
        assert!(port_article(&html, "xbox-series").contains("0 reviews"));
        let filter = html
            .split("id=\"port-filter\"")
            .nth(1)
            .unwrap_or("")
            .split("</div>")
            .next()
            .unwrap_or("");
        let all = filter
            .split("data-port=\"all\"")
            .nth(1)
            .unwrap_or("")
            .split("</button>")
            .next()
            .unwrap_or("");
        assert!(all.contains(">74<"), "{all}");
        assert!(all.contains("score-meta-num"), "{all}");
        assert!(!all.contains("class=\"provisional\""), "{all}");
        let pc_chip = filter
            .split("data-port=\"pc\"")
            .nth(1)
            .unwrap_or("")
            .split("</button>")
            .next()
            .unwrap_or("");
        assert!(pc_chip.contains(">70<"), "{pc_chip}");
        assert!(pc_chip.contains("score-meta-num"), "{pc_chip}");
        assert!(!pc_chip.contains("class=\"provisional\""), "{pc_chip}");
        let ld = game_json_ld(&game, "thief-remastered");
        assert!(ld.contains("\"@type\":\"AggregateRating\""), "{ld}");
        assert!(ld.contains("\"ratingValue\":\"74\""), "{ld}");
        assert!(ld.contains("\"ratingCount\":3"), "{ld}");
        assert!(ld.contains("\"PC\""), "{ld}");
        assert!(!ld.contains("pc-microsoft-windows"), "{ld}");
        assert!(!ld.contains("xbox-series-x-s"), "{ld}");
        let index = games_index_json(std::slice::from_ref(&game));
        let items: Vec<serde_json::Value> = serde_json::from_str(&index).unwrap();
        let keys: std::collections::BTreeSet<String> =
            items[0].as_object().unwrap().keys().cloned().collect();
        let expected: std::collections::BTreeSet<String> = [
            "cover",
            "early",
            "mean",
            "platform_labels",
            "platforms",
            "provisional",
            "released",
            "reviews",
            "score",
            "slug",
            "title",
            "year",
        ]
        .into_iter()
        .map(str::to_string)
        .collect();
        assert_eq!(keys, expected);
        assert_eq!(items[0]["reviews"], 3);
        assert_eq!(items[0]["score"], 74.0);
        let platforms = items[0]["platforms"].as_array().unwrap();
        assert!(platforms.iter().any(|item| item == "pc"));
        assert!(platforms.iter().any(|item| item == "xbox-series"));
        assert!(!platforms.iter().any(|item| item == "pc-microsoft-windows"));
        assert!(!platforms.iter().any(|item| item == "xbox-series-x-s"));
        let cell = release_score_cell(&game);
        assert!(cell.contains(">74<"), "{cell}");
        assert!(!cell.contains("port-card"), "{cell}");
        assert!(!cell.contains("Nintendo Switch 2"), "{cell}");

        let mut elden = bare_game(
            "elden-ring",
            "Elden Ring",
            2022,
            &["pc", "ps5", "switch-2"],
            Some(92.0),
        );
        elden.review_count = 1;
        elden.reviews = vec![bare_review(
            "A landmark open world.",
            "https://www.ign.com/articles/elden-ring-review",
            &[],
        )];
        let elden_ctx = PageCtx {
            games: std::slice::from_ref(&elden),
            catalog: &catalog,
            slugs: &slugs,
        };
        let elden_html = game_page(&elden, "name", &elden_ctx);
        let original = review_block(&elden_html, "ign.com/articles/elden-ring-review");
        assert!(original.contains("data-platforms=\"\""), "{original}");
        assert!(port_article(&elden_html, "switch-2").contains("No score yet"));

        let mut oot = bare_game(
            "ocarina",
            "Ocarina of Time",
            1998,
            &["nintendo-64"],
            Some(96.0),
        );
        oot.review_count = 1;
        oot.reviews = vec![bare_review(
            "Ocarina of Time is honestly as close to video game perfection.",
            "https://www.nintendolife.com/reviews/n64/legend_of_zelda_ocarina_of_time",
            &[],
        )];
        let oot_ctx = PageCtx {
            games: std::slice::from_ref(&oot),
            catalog: &catalog,
            slugs: &slugs,
        };
        let oot_html = game_page(&oot, "name", &oot_ctx);
        let n64 = port_article(&oot_html, "n64");
        assert!(n64.contains("Nintendo 64"), "{n64}");
        assert!(n64.contains("1 review"), "{n64}");
        assert!(n64.contains("provisional score"), "{n64}");
        let oot_review = review_block(&oot_html, "/reviews/n64/");
        assert!(oot_review.contains("data-platforms=\"n64\""), "{oot_review}");
    }

    #[test]
    fn breath_of_the_wild_ports_ignore_machines_the_game_never_shipped_on() {
        let catalog = vec!["switch".into(), "switch-2".into(), "wii-u".into()];
        let switch_2 = bare_review("The Switch 2 edition is the one to replay.", "", &[]);
        assert_eq!(review_port_keys(&switch_2, &catalog), vec!["switch-2".to_string()]);
        let mut unverifiable = bare_review("A landmark adventure.", "", &[]);
        assert!(!counts_for_score(&unverifiable));
        assert!(!verifiable_url(unverifiable.review_url.as_deref()));
        unverifiable.review_url = None;
        unverifiable.verifiable = false;
        assert!(!counts_for_score(&unverifiable));
        unverifiable.review_url = Some("https://easyallies.com".into());
        unverifiable.verifiable = false;
        assert!(!counts_for_score(&unverifiable));
        assert!(!verifiable_url(unverifiable.review_url.as_deref()));
        unverifiable.review_url = Some("https://www.savethechildren.org/us/ways-to-help".into());
        assert!(!counts_for_score(&unverifiable));
        unverifiable.review_url = Some("https://ign.com/articles/zelda".into());
        unverifiable.verifiable = true;
        assert!(counts_for_score(&unverifiable));
        let original = bare_review("A landmark adventure.", "https://ign.com/articles/zelda", &[]);
        assert!(review_port_keys(&original, &catalog).is_empty());
        let nintendo_life = bare_review(
            "Ocarina of Time is honestly as close to video game perfection.",
            "https://www.nintendolife.com/reviews/n64/legend_of_zelda_ocarina_of_time",
            &[],
        );
        assert_eq!(
            review_port_keys(&nintendo_life, &["n64".to_string()]),
            vec!["n64".to_string()]
        );
        assert_eq!(platform_key("nintendo-64"), "n64");
        let switch_2_url = bare_review(
            "",
            "https://www.nintendolife.com/reviews/nintendo-switch-2/thief-the-dark-project-remastered",
            &[],
        );
        assert_eq!(
            review_port_keys(
                &switch_2_url,
                &["pc".to_string(), "ps5".to_string(), "switch".to_string(), "switch-2".to_string()]
            ),
            vec!["switch-2".to_string()]
        );
        let pc_only = bare_review(
            "",
            "https://www.pcgamer.com/games/third-person-shooter/thief-review/",
            &[],
        );
        assert!(
            review_port_keys(
                &pc_only,
                &["pc".to_string(), "ps4".to_string(), "ps5".to_string(), "switch".to_string()]
            )
            .is_empty()
        );
        let aside = bare_review(
            "It doesn't feature eye-popping graphics like games on PC and PS4.",
            "https://example.com/beyond-playstation/zelda-review",
            &[],
        );
        assert!(review_port_keys(&aside, &catalog).is_empty());
        let stored = bare_review("A landmark adventure.", "", &["ps1"]);
        assert!(review_port_keys(&stored, &catalog).is_empty());
    }

    #[test]
    fn aggregator_hundred_is_shown_on_the_outlet_scale() {
        assert_eq!(presented_raw("ign", Some(90.0), Some(100.0), 90.0), "9/10");
        assert_eq!(presented_raw("eurogamer", Some(80.0), Some(100.0), 80.0), "4/5");
        assert_eq!(presented_raw("gamesradar", Some(100.0), Some(100.0), 100.0), "5/5");
        assert_eq!(presented_raw("jeuxvideo-com", Some(80.0), Some(100.0), 80.0), "16/20");
        assert_eq!(presented_raw("weekly-famitsu", Some(90.0), Some(100.0), 90.0), "36/40");
        assert_eq!(presented_raw("pc-gamer", Some(85.0), Some(100.0), 85.0), "85/100");
        assert_eq!(presented_raw("ign", Some(8.5), Some(10.0), 85.0), "8.5/10");
    }

    #[test]
    fn strips_trailing_metacritic_tags() {
        assert_eq!(
            clean_synopsis("A great adventure. [GTA VI]"),
            "A great adventure."
        );
        assert_eq!(
            clean_synopsis("Paint job. [Xbox Live Arcade] [Namco Bandai Games]"),
            "Paint job."
        );
        assert_eq!(clean_synopsis("No tags here."), "No tags here.");
    }

    #[test]
    fn synopsis_entities_render_as_quotes_not_as_text() {
        let decoded = decode_entities("christened the &quot;Best RPG Creation&quot;");
        assert_eq!(decoded, "christened the \"Best RPG Creation\"");
        assert_eq!(esc(&decoded), "christened the &quot;Best RPG Creation&quot;");
        assert!(!esc(&decoded).contains("&amp;quot;"));
    }

    #[test]
    fn synopsis_ampersand_and_plain_characters_stay_escaped() {
        assert_eq!(decode_entities("Tom &amp; Jerry"), "Tom & Jerry");
        assert_eq!(esc(&decode_entities("Tom &amp; Jerry")), "Tom &amp; Jerry");
        assert_eq!(esc(&decode_entities("a < b & c")), "a &lt; b &amp; c");
        assert_eq!(decode_entities("&#8220;Quoted&#8221; &#x2014; done"), "\u{201c}Quoted\u{201d} \u{2014} done");
        assert_eq!(decode_entities("Unknown &foo; stays"), "Unknown &foo; stays");
    }

    #[test]
    fn empty_score_games_use_honest_critics_say_state() {
        let Ok(db) = crate::db::Database::open("sourcecritic.db") else {
            return;
        };
        let mut games = Vec::new();
        for slug in [
            "resident-evil-code-veronica",
            "due-process",
            "judas",
            "ark-2",
            "skies-of-arcadia",
            "5d-chess-with-multiverse-time-travel",
            "totally-accurate-battlegrounds",
        ] {
            if let Ok(Some(game)) = db.get_game(slug) {
                games.push(game);
            }
        }
        if games.is_empty() {
            return;
        }
        let catalog = best_catalog(&games);
        let slugs: BTreeMap<String, String> = games
            .iter()
            .map(|game| (game.slug.clone(), public_slug(&game.slug, &game.title)))
            .collect();
        let ctx = PageCtx {
            games: &games,
            catalog: &catalog,
            slugs: &slugs,
        };
        for game in &games {
            let html = game_page(game, "name", &ctx);
            assert_eq!(hero_adjusted_score(&html), None, "{} hero", game.slug);
            assert!(html.contains(">No score yet<"), "{} no-score label", game.slug);
            assert!(
                html.contains("no critic consensus"),
                "{} empty critics-say",
                game.slug
            );
            assert!(
                !html.contains("worth it") && !html.contains("Recommend"),
                "{} must not invent a recommend badge",
                game.slug
            );
            let ld = game_json_ld(game, &game.slug);
            assert!(!ld.contains("aggregateRating"), "{} ld", game.slug);
            assert_eq!(hero_review_count(&html), Some(0));
            assert_eq!(html.matches("<div class=\"review\"").count(), 0);
        }
    }

    #[test]
    fn god_of_war_critics_say_stays_on_page_reviews() {
        let Ok(db) = crate::db::Database::open("sourcecritic.db") else {
            return;
        };
        let Some(game) = db.get_game("god-of-war").unwrap() else {
            return;
        };
        let catalog = BestCatalog {
            hubs: BTreeSet::new(),
            years: BTreeSet::new(),
        };
        let slugs = BTreeMap::new();
        let ctx = PageCtx {
            games: std::slice::from_ref(&game),
            catalog: &catalog,
            slugs: &slugs,
        };
        let html = game_page(&game, "name", &ctx);
        let score = hero_adjusted_score(&html).expect("god-of-war hero");
        assert!(score > 0.0 && score.is_finite(), "{score}");
        assert!(html.contains("What critics say about"));
        assert!(html.contains("id=\"critics-say\""));
        assert!(!html.contains("no critic consensus"));
        let plain = html
            .split("id=\"critics-say\"")
            .nth(1)
            .and_then(|rest| rest.split("</section>").next())
            .unwrap_or_default();
        let words = plain.split_whitespace().count();
        assert!((120..=260).contains(&words), "critics-say words={words}");
        assert!(critics_say_foreign_citation(&html).is_none(), "{html}");
        let ld = game_json_ld(&game, &game.slug);
        assert!(ld.contains("aggregateRating"), "{ld}");
        let listed = html.matches("<div class=\"review\"").count();
        assert!(listed >= 1);
        assert_eq!(hero_review_count(&html), Some(listed));
        let title = super::super::consensus::game_document_title(
            &game.title,
            adjusted_score(&game),
            listed,
        );
        assert!(title.contains("SourceCritic score"));
        assert!(title.contains("verifiable critics"));
        let critics = critics_say_section_html(&html).unwrap_or("");
        assert!(!critics.contains("If you own a PS4"), "{critics}");
        assert!(!critics.contains("“God of War is a”"), "{critics}");
        assert!(
            critics.contains("Outstanding characters")
                || critics.contains("brilliant")
                || critics.contains("masterpiece")
                || critics.contains("best games"),
            "{critics}"
        );
    }

    #[test]
    fn december_2026_release_week_is_curated() {
        let Ok(db) = crate::db::Database::open("sourcecritic.db") else {
            return;
        };
        let games = db.list_games().expect("games");
        let monday = days_from_civil(2026, 12, 7);
        let sunday = monday + 6;
        let (out, coming) = release_week_sections(&games, monday, sunday);
        assert!(
            (15..=40).contains(&out.len()),
            "this week listed {}: {:?}",
            out.len(),
            out.iter().map(|game| &game.title).collect::<Vec<_>>()
        );
        assert!(
            out.iter().any(|game| game.slug == "attack-on-titan-3"),
            "Attack on Titan 3 has a verifiable review in the window"
        );
        assert!(coming.len() <= RELEASE_COMING_CAP, "coming {}", coming.len());
        assert!(
            coming.iter().all(|game| {
                release_date(game).is_some_and(|day| day > sunday && day <= sunday + 28)
            }),
            "coming soon left the four-week window"
        );
        for game in out.iter().chain(coming.iter()) {
            assert!(!release_title_is_junk(&game.title), "{}", game.title);
            assert_ne!(game.slug, "palia");
            assert_ne!(game.slug, "monster-hunter-wilds");
        }
        for game in &games {
            let Some(day) = release_date(game) else {
                continue;
            };
            if !(monday..=sunday).contains(&day) || release_title_is_junk(&game.title) {
                continue;
            }
            if release_has_outlet_review(game) {
                assert!(
                    out.iter().any(|listed| listed.slug == game.slug),
                    "reviewed game missing: {}",
                    game.title
                );
            }
        }
        let ancestors = out.iter().position(|game| game.slug == "ancestors-the-humankind-odyssey");
        let replaced = out.iter().position(|game| game.slug == "replaced");
        if let (Some(ancestors), Some(replaced)) = (ancestors, replaced) {
            assert!(ancestors < replaced, "reviewed games sort ahead of hype");
        }
        let range = format_week_range(monday, sunday);
        let pages = release_pages(&games);
        let (_, html) = pages
            .iter()
            .find(|(_, html)| {
                html.contains(&range)
                    && html.contains("<h2>Out this week</h2>")
                    && !html.contains("noindex")
            })
            .expect("curated releases page");
        assert!(html.len() < 150_000, "html {} bytes", html.len());
        assert!(html.contains("New game releases"));
        assert!(html.contains("\"@type\":\"ItemList\""));
        let description = format!(
            "{count} games out {range} plus {soon} dated in the following four weeks on SourceCritic.",
            count = out.len(),
            soon = coming.len(),
        );
        assert!(html.contains(&description), "{description}");
        let item_list = html
            .split("\"@type\":\"ItemList\"")
            .nth(1)
            .unwrap()
            .split("</script>")
            .next()
            .unwrap();
        assert_eq!(item_list.matches("\"@type\":\"ListItem\"").count(), out.len());
        let (out_html, coming_html) = html.split_once("<h2>Coming soon</h2>").unwrap();
        assert_eq!(out_html.matches("class=\"release-row\"").count(), out.len());
        assert_eq!(coming_html.matches("class=\"release-row\"").count(), coming.len());
        assert!(!html.contains("<strong>Null</strong>"));
        assert!(!html.contains("Power Racing Bundle"));
        assert!(!html.contains("Polish Pierogi Simulator"));
        assert!(!html.contains("Desktop Drill"));
        assert!(!html.contains("/game/palia/"));
        assert!(!html.contains("/game/monster-hunter-wilds/"));
        let attack = out_html
            .split("<strong>Attack on Titan 3</strong>")
            .nth(1)
            .expect("attack row")
            .split("</a>")
            .next()
            .unwrap();
        assert!(attack.contains(">73<"), "{attack}");
        assert!(attack.contains(".58"), "{attack}");
        assert!(attack.contains("provisional score"), "{attack}");

        if monday_of_iso_week(iso_year_week(today_ordinal()).0, iso_year_week(today_ordinal()).1) == monday
        {
            let carousel = week_carousel(&games);
            let slide = carousel
                .split("id=\"week-slide-0\"")
                .nth(1)
                .unwrap()
                .split("id=\"week-slide-1\"")
                .next()
                .unwrap();
            let mut day: Vec<&GameView> = games
                .iter()
                .filter(|game| {
                    release_date(game).is_some_and(|released| released == monday)
                        && release_calendar_game(game)
                })
                .collect();
            day.sort_by(|a, b| b.hypes.cmp(&a.hypes).then_with(|| a.title.cmp(&b.title)));
            day.truncate(3);
            assert_eq!(slide.matches("class=\"release-row\"").count(), day.len());
            assert!(day.iter().any(|game| game.slug == "attack-on-titan-3"));
            for game in &day {
                assert!(slide.contains(&game.title), "carousel missing {}", game.title);
            }
            assert!(!slide.contains("Polish Pierogi Simulator"));
        }
    }

    #[test]
    fn catalog_ports_keep_the_overall_score_and_the_original_date() {
        let Ok(db) = crate::db::Database::open("sourcecritic.db") else {
            return;
        };
        let Some(thief) = db.get_game("thief-remastered").unwrap() else {
            return;
        };
        let catalog = BestCatalog {
            hubs: BTreeSet::new(),
            years: BTreeSet::new(),
        };
        let slugs = BTreeMap::new();
        let ctx = PageCtx {
            games: std::slice::from_ref(&thief),
            catalog: &catalog,
            slugs: &slugs,
        };
        let html = game_page(&thief, "name", &ctx);
        assert_eq!(hero_adjusted_score(&html).map(|score| score.round() as i64), Some(84));
        assert_eq!(hero_review_count(&html), Some(3), "{html}");
        let nintendo = review_block(&html, "nintendolife.com/reviews/nintendo-switch-2/");
        assert!(nintendo.contains("data-platforms=\"switch-2\""), "{nintendo}");
        let pc_gamer = review_block(&html, "pcgamer.com/");
        assert!(pc_gamer.contains("data-platforms=\"\""), "{pc_gamer}");
        let euro = review_block(&html, "eurogamer.net/");
        assert!(euro.contains("data-platforms=\"\""), "{euro}");
        let switch_2 = port_article(&html, "switch-2");
        assert!(switch_2.contains("1 review"), "{switch_2}");
        assert!(switch_2.contains("provisional score"), "{switch_2}");
        assert!(port_article(&html, "pc").contains("No score yet"));
        assert!(port_article(&html, "ps5").contains("No score yet"));
        assert!(port_article(&html, "xbox-series").contains("No score yet"));
        assert!(!html.contains("data-port=\"pc-microsoft-windows\""));
        assert!(!html.contains("data-port=\"xbox-series-x-s\""));
        let ld = game_json_ld(&thief, "thief-remastered");
        assert!(ld.contains("\"ratingCount\":3"), "{ld}");
        assert!(ld.contains("\"ratingValue\":\"84\""), "{ld}");
        let index = games_index_json(std::slice::from_ref(&thief));
        assert!(!index.contains("port_score"));
        assert!(index.contains("\"reviews\":3"));
        let cell = release_score_cell(&thief);
        assert!(cell.contains(">83<"), "{cell}");
        assert!(cell.contains(".67"), "{cell}");
        assert!(cell.contains("provisional score"), "{cell}");
        assert!(!cell.contains("port-card"), "{cell}");
        assert!(!cell.contains("Nintendo Switch 2"), "{cell}");

        let elden = db.get_game("elden-ring").unwrap().expect("elden ring");
        let ports = catalog_port_keys(&elden);
        assert!(ports.iter().any(|key| key == "switch-2"));
        let original = elden.reviews.iter().find(|review| {
            review
                .review_url
                .as_deref()
                .unwrap_or("")
                .contains("destructoid.com/reviews/review-elden-ring")
        });
        let original = original.expect("the 2022 Destructoid Elden Ring review");
        assert!(
            !review_port_keys(original, &ports).iter().any(|key| key == "switch-2"),
            "{:?}",
            original.review_url
        );

        let oot = db
            .get_game("the-legend-of-zelda-ocarina-of-time")
            .unwrap()
            .expect("oot");
        let oot_ports = catalog_port_keys(&oot);
        assert_eq!(oot_ports, vec!["n64".to_string()]);
        let life = oot
            .reviews
            .iter()
            .find(|review| {
                review
                    .review_url
                    .as_deref()
                    .unwrap_or("")
                    .contains("/reviews/n64/")
            })
            .expect("nintendo life oot");
        assert_eq!(review_port_keys(life, &oot_ports), vec!["n64".to_string()]);

        let palia = db.get_game("palia").unwrap().expect("palia");
        assert!(
            palia.released_on.as_deref().unwrap_or("").starts_with("2023-"),
            "{:?}",
            palia.released_on
        );
        let wilds = db.get_game("monster-hunter-wilds").unwrap().expect("wilds");
        assert_eq!(wilds.released_on.as_deref(), Some("2025-02-28"));
    }

    #[test]
    #[ignore = "opens the live DB and renders every game page"]
    fn audit_rendered_game_pages() {
        let db = crate::db::Database::open("sourcecritic.db").expect("db");
        let files = render_all_pages(&db).expect("render");
        audit_pages(&files).expect("audit");
    }
}

    
