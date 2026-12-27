//! Critic consensus copy for game pages.
//!
//! Only verifiable scored reviews that already appear on the page may be used.
//! Regional outlet aliases are collapsed when weighing agreement so the same
//! network is not treated as independent consensus.

use std::collections::{BTreeMap, BTreeSet};

use crate::db::ReviewView;

/// Theme labels mined from on-page excerpts (never invented beyond the lexicon).
const THEMES: &[(&str, &[&str])] = &[
    ("combat", &["combat", "fighting", "battles", "boss fights", "melee", "gunplay", "encounters"]),
    ("story", &["story", "narrative", "plot", "writing", "script", "tale", "storytelling"]),
    ("characters", &["character", "characters", "cast", "protagonist", "kratos", "companion"]),
    ("world", &["world", "setting", "universe", "lore", "mythology", "open world", "sandbox"]),
    ("exploration", &["exploration", "explore", "discovery", "side quests", "quests"]),
    ("graphics", &["graphics", "visuals", "looks", "animation", "art direction", "cinemat"]),
    ("music", &["music", "soundtrack", "score", "audio", "sound design"]),
    ("gameplay", &["gameplay", "mechanics", "systems", "controls", "pacing", "level design"]),
    ("atmosphere", &["atmosphere", "tone", "mood", "immersion", "immersive"]),
    ("performance", &["performance", "frame rate", "framerate", "bugs", "glitches", "technical", "crash"]),
    ("repetition", &["repetitive", "repetition", "grind", "padding", "fetch quest"]),
    ("camera", &["camera", "awkward camera"]),
    ("length", &["too short", "brief", "lengthy", "campaign length", "runtime"]),
    ("difficulty", &["difficulty", "challenging", "punishing", "steep learning"]),
    ("multiplayer", &["multiplayer", "co-op", "online", "matchmaking", "pvp"]),
    ("value", &["worth playing", "must-play", "masterpiece", "disappointing", "mediocre"]),
];

const PRAISE_CUES: &[&str] = &[
    "best",
    "brilliant",
    "outstanding",
    "excellent",
    "incredible",
    "masterpiece",
    "rewarding",
    "unforgettable",
    "amazing",
    "superb",
    "flawless",
    "stunning",
    "delight",
    "impressive",
    "great",
    "wonderful",
    "engaging",
    "compelling",
];

const CRITICISM_CUES: &[&str] = &[
    "problem",
    "issues",
    "frustrating",
    "repetitive",
    "disappoint",
    "awkward",
    "bugs",
    "glitch",
    "tedious",
    "shallow",
    "uneven",
    "lacking",
    "fails",
    "messy",
    "clunky",
    "boring",
    "mediocre",
    "unfortunate",
    "needs more",
    "cannot",
];

#[derive(Debug, Clone)]
struct ScoredReview<'a> {
    review: &'a ReviewView,
    family: String,
    href: Option<&'a str>,
}

/// HTML block placed near the top of every game page.
pub(crate) fn critics_say_section(
    title: &str,
    score: Option<f64>,
    reviews: &[&ReviewView],
) -> String {
    let heading = format!("What critics say about {}", esc(title));
    if reviews.is_empty() || score.is_none() {
        return format!(
            "<section class=\"critics-say\" id=\"critics-say\">\
               <h2>{heading}</h2>\
               <p class=\"muted\">SourceCritic does not yet list any verifiable scored critic reviews for {title_esc}, so there is no critic consensus to summarize. Grades count only when an article-level or archive.org link lets a reader check the original score.</p>\
             </section>",
            heading = heading,
            title_esc = esc(title),
        );
    }

    let score = score.expect("checked");
    let body = consensus_prose(title, score, reviews);
    let paragraphs = body
        .split("\n\n")
        .filter(|part| !part.trim().is_empty())
        .map(|part| format!("<p>{}</p>", part.trim()))
        .collect::<Vec<_>>()
        .join("");

    format!(
        "<section class=\"critics-say\" id=\"critics-say\">\
           <h2>{heading}</h2>\
           <div class=\"critics-say-body\">{paragraphs}</div>\
         </section>",
        heading = heading,
        paragraphs = paragraphs,
    )
}

/// `"1 review"` / `"2 reviews"` (and the same for critic/outlet/game nouns).
pub(crate) fn count_label(n: usize, singular: &str, plural: &str) -> String {
    if n == 1 {
        format!("1 {singular}")
    } else {
        format!("{n} {plural}")
    }
}

/// Browser `<title>` / og:title / twitter:title for a game page.
pub(crate) fn game_document_title(title: &str, score: Option<f64>, count: usize) -> String {
    match score {
        Some(score) => format!(
            "{title} reviews: SourceCritic score {n} from {critics}",
            n = round_score(score),
            critics = count_label(count, "verifiable critic", "verifiable critics"),
        ),
        None => format!("{title} reviews: no SourceCritic score yet"),
    }
}

/// True when `title` already ends with a parenthesized four-digit year, e.g. `God of War (2005)`.
fn title_ends_with_paren_year(title: &str) -> bool {
    let trimmed = title.trim_end();
    let Some(rest) = trimmed.strip_suffix(')') else {
        return false;
    };
    let Some((before, year)) = rest.rsplit_once('(') else {
        return false;
    };
    if !before.is_empty() && !before.ends_with(' ') {
        // Require a space before '(' so "Thing(2005)" is not treated as titled-with-year.
        // Actual catalog titles use "Name (YYYY)".
        return false;
    }
    year.len() == 4 && year.chars().all(|ch| ch.is_ascii_digit())
}

fn meta_year_bit(title: &str, year: Option<i32>) -> String {
    if title_ends_with_paren_year(title) {
        return String::new();
    }
    year.map(|y| format!(" ({y})")).unwrap_or_default()
}

/// Meta / og / twitter description. Must stay unique across games.
pub(crate) fn game_meta_description(
    title: &str,
    year: Option<i32>,
    platforms: &[String],
    score: Option<f64>,
    count: usize,
    reviews: &[&ReviewView],
) -> String {
    let year_bit = meta_year_bit(title, year);
    let platform_bit = if platforms.is_empty() {
        String::new()
    } else {
        format!(
            " Platforms: {}.",
            platforms
                .iter()
                .map(|p| p.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    match score {
        Some(score) => {
            let norms: Vec<f64> = reviews.iter().map(|r| r.raw_score_norm).collect();
            let (lo, hi) = min_max(&norms).unwrap_or((score, score));
            let lo_n = round_score(lo);
            let hi_n = round_score(hi);
            let grades = if count == 1 || lo_n == hi_n {
                format!("Critic grade: {lo_n}.")
            } else {
                format!("Critic grades span {lo_n}–{hi_n}.")
            };
            let theme = meta_theme_clause(reviews);
            format!(
                "{title}{year_bit} reviews: SourceCritic score {n} from {critics}. {grades}{theme}{platform_bit}",
                n = round_score(score),
                critics = count_label(count, "verifiable critic", "verifiable critics"),
            )
        }
        None => format!(
            "{title}{year_bit}: no SourceCritic score yet — SourceCritic has no verifiable scored critic reviews to aggregate.{platform_bit}"
        ),
    }
}

fn meta_theme_clause(reviews: &[&ReviewView]) -> String {
    let scored = prepare(reviews);
    let (praise, criticism) = theme_sets(&scored);
    match (praise.first(), criticism.first()) {
        (Some(p), Some(c)) if p != c => {
            format!(" Reviewers often highlight {p}, with reservations about {c}.")
        }
        (Some(p), _) => format!(" Reviewers often highlight {p}."),
        (None, Some(c)) => format!(" Reservations often mention {c}."),
        _ => String::new(),
    }
}

fn consensus_prose(title: &str, score: f64, reviews: &[&ReviewView]) -> String {
    let scored = prepare(reviews);
    let count = scored.len();
    let families: BTreeSet<&str> = scored.iter().map(|r| r.family.as_str()).collect();
    let family_count = families.len();
    let norms: Vec<f64> = scored.iter().map(|r| r.review.raw_score_norm).collect();
    let (lo, hi) = min_max(&norms).unwrap_or((score, score));
    let spread = hi - lo;
    let (praise, criticism) = theme_sets(&scored);
    let quotes = pick_quotes(&scored, &praise, &criticism);
    let variant = slug_variant(title);

    let mut parts: Vec<String> = Vec::new();

    // Opening: consensus + score + sample size (outlet families, not regional doubles).
    parts.push(opening_paragraph(
        title, score, count, family_count, lo, hi, spread, variant,
    ));

    // Praise from shared excerpt themes + optional short quote.
    parts.push(praise_paragraph(title, &praise, &quotes, count, variant));

    // Criticism / caveats — honest when thin or tightly positive.
    parts.push(criticism_paragraph(
        title, &criticism, &quotes, count, spread, variant,
    ));

    // Closing: spread detail + how to read the list below.
    parts.push(closing_paragraph(
        title, count, family_count, lo, hi, spread, variant,
    ));

    let mut text = parts.join("\n\n");
    text = ensure_word_range(&text, title, score, count, lo, hi, spread, &scored);
    text
}

fn opening_paragraph(
    title: &str,
    score: f64,
    count: usize,
    family_count: usize,
    lo: f64,
    hi: f64,
    spread: f64,
    variant: usize,
) -> String {
    let n = round_score(score);
    let band = score_band(score);
    let spread_phrase = spread_phrase(spread, count);
    let outlet_phrase = if family_count < count {
        format!(
            "{} from {} (regional editions of the same outlet are not treated as separate voices)",
            count_label(count, "verifiable critic score", "verifiable critic scores"),
            count_label(family_count, "outlet family", "outlet families"),
        )
    } else if count == 1 {
        "a single verifiable critic score".to_string()
    } else {
        count_label(count, "verifiable critic score", "verifiable critic scores")
    };

    match variant % 3 {
        0 => format!(
            "Across {outlet_phrase} listed for {title}, SourceCritic’s adjusted score is {n}. That places the game in {band} territory among the scored reviews on this page. Normalized outlet grades run from {lo} to {hi}; {spread_phrase}.",
            lo = round_score(lo),
            hi = round_score(hi),
        ),
        1 => format!(
            "SourceCritic’s adjusted score for {title} is {n}, built only from {outlet_phrase}. On the 0–100 scale used here the published grades sit between {lo} and {hi}. Overall reception reads as {band}; {spread_phrase}.",
            lo = round_score(lo),
            hi = round_score(hi),
        ),
        _ => format!(
            "The verifiable critics on this {title} page yield an adjusted SourceCritic score of {n} from {outlet_phrase}. Reception lands in {band} range, with normalized scores from {lo} through {hi}. {spread_cap}.",
            lo = round_score(lo),
            hi = round_score(hi),
            spread_cap = capitalize(&spread_phrase),
        ),
    }
}

fn praise_paragraph(
    title: &str,
    praise: &[String],
    quotes: &Quotes,
    count: usize,
    variant: usize,
) -> String {
    let theme_bit = if praise.is_empty() {
        if count <= 2 {
            format!(
                "With only a small set of verifiable scored reviews, shared thematic praise for {title} is limited to what those outlets actually wrote on this page"
            )
        } else {
            format!(
                "The scored reviews for {title} do not cluster around one repeated praise theme in the excerpts shown here; agreement shows up more clearly in the grades than in overlapping wording"
            )
        }
    } else if praise.len() == 1 {
        format!(
            "Where several excerpts overlap, the recurring praise for {title} centers on {theme}",
            theme = praise[0]
        )
    } else {
        format!(
            "Excerpts that appear on this page most often praise {title} for {a} and {b}",
            a = praise[0],
            b = praise.get(1).map(String::as_str).unwrap_or("other strengths noted by critics"),
        )
    };

    let quote_bit = match &quotes.praise {
        Some(q) => format!(
            " {outlet} puts it as “{phrase}” in the <a href=\"{href}\" rel=\"noopener noreferrer\" target=\"_blank\">review linked from this page</a>.",
            outlet = esc(&q.outlet_name),
            phrase = esc(&q.phrase),
            href = esc(&q.href),
        ),
        None => String::new(),
    };

    let bridge = match variant % 2 {
        0 => format!("{theme_bit}.{quote_bit}"),
        _ => format!("{theme_bit}.{quote_bit} That reading comes only from the scored, linkable reviews listed below—not from outlets absent from this page."),
    };
    bridge
}

fn criticism_paragraph(
    title: &str,
    criticism: &[String],
    quotes: &Quotes,
    count: usize,
    spread: f64,
    variant: usize,
) -> String {
    let theme_bit = if criticism.is_empty() {
        if count <= 2 {
            format!(
                "The listed reviews do not yet supply a repeated criticism theme for {title}; reservations, if any, sit in individual write-ups rather than a shared complaint"
            )
        } else if spread < 12.0 {
            format!(
                "Critical pushback is muted in the on-page excerpts: with grades clustered tightly, {title} draws few repeated complaints across outlets"
            )
        } else {
            format!(
                "Even with a wider score spread, the excerpts shown here do not converge on one dominant criticism of {title}; dissent is visible mainly in the grades"
            )
        }
    } else if criticism.len() == 1 {
        format!(
            "The main recurring reservation about {title} in these excerpts concerns {theme}",
            theme = criticism[0]
        )
    } else {
        format!(
            "Recurring reservations about {title} point to {a} and {b}",
            a = criticism[0],
            b = criticism[1]
        )
    };

    let quote_bit = match &quotes.criticism {
        Some(q) => format!(
            " {outlet} notes “{phrase}” via the <a href=\"{href}\" rel=\"noopener noreferrer\" target=\"_blank\">same review URL</a> shown in the list below.",
            outlet = esc(&q.outlet_name),
            phrase = esc(&q.phrase),
            href = esc(&q.href),
        ),
        None => String::new(),
    };

    match variant % 2 {
        0 => format!("{theme_bit}.{quote_bit}"),
        _ => format!(
            "{theme_bit}.{quote_bit} Those caveats are paraphrased from the verifiable reviews already on this page; nothing outside that set is counted."
        ),
    }
}

fn closing_paragraph(
    title: &str,
    count: usize,
    family_count: usize,
    lo: f64,
    hi: f64,
    spread: f64,
    variant: usize,
) -> String {
    let lo_i = round_score(lo);
    let hi_i = round_score(hi);
    let spread_i = round_score(spread);
    let family_note = if family_count < count {
        format!(
            " Counting by outlet family rather than every regional alias, that is {family_count} distinct voices among {count} scored links."
        )
    } else {
        String::new()
    };

    match variant % 3 {
        0 => format!(
            "Score spread on this page runs {spread_i} points ({lo_i}–{hi_i}).{family_note} The outlet cards below are the evidence: each counted grade includes an article-level or archive.org link so the original review can be checked. SourceCritic does not add outside scores to this summary."
        ),
        1 => format!(
            "Readers comparing takes on {title} will see normalized scores between {lo_i} and {hi_i} (a {spread_i}-point window).{family_note} Use the review list for full excerpts and links; this block only restates themes that already appear there."
        ),
        _ => format!(
            "How wide is the disagreement? {spread_i} points separate the lowest and highest normalized grades ({lo_i} to {hi_i}).{family_note} If a claim is not backed by a scored, verifiable review on this {title} page, it does not belong in the consensus above."
        ),
    }
}

fn ensure_word_range(
    text: &str,
    title: &str,
    score: f64,
    count: usize,
    lo: f64,
    hi: f64,
    spread: f64,
    scored: &[ScoredReview<'_>],
) -> String {
    let mut text = text.to_string();
    let mut words = word_count(&strip_tags(&text));
    if words < 120 {
        let mut extras = Vec::new();
        extras.push(format!(
            "Only reviews with an openable original article or web.archive.org snapshot count toward the SourceCritic score for {title}; hub pages and mismatched articles are excluded before this summary is written."
        ));
        if count >= 3 {
            let high = scored.iter().filter(|r| r.review.raw_score_norm >= 90.0).count();
            let low = scored.iter().filter(|r| r.review.raw_score_norm < 70.0).count();
            extras.push(format!(
                "Of the {count} counted grades, {high} sit at 90 or above and {low} fall below 70 on the normalized scale, which helps explain why the adjusted score lands at {n}.",
                n = round_score(score),
            ));
        } else {
            extras.push(format!(
                "Because the sample is still thin, the adjusted score of {n} should be read as an early signal rather than a settled multi-outlet verdict for {title}.",
                n = round_score(score),
            ));
        }
        extras.push(format!(
            "The gap between {lo} and {hi} ({spread_pts} points) is the full spread visible in the scored list—not an estimate from other aggregators.",
            lo = round_score(lo),
            hi = round_score(hi),
            spread_pts = round_score(spread),
        ));
        for extra in extras {
            if word_count(&strip_tags(&text)) >= 120 {
                break;
            }
            text.push_str("\n\n");
            text.push_str(&extra);
        }
        words = word_count(&strip_tags(&text));
    }
    if words > 220 {
        text = trim_to_words(&text, 215);
    }
    text
}

#[derive(Default)]
struct Quotes {
    praise: Option<Quote>,
    criticism: Option<Quote>,
}

struct Quote {
    outlet_name: String,
    phrase: String,
    href: String,
}

fn pick_quotes(scored: &[ScoredReview<'_>], praise: &[String], criticism: &[String]) -> Quotes {
    let mut out = Quotes::default();
    let mut used_families: BTreeSet<String> = BTreeSet::new();

    // Prefer a high-scoring review with a praise cue for the praise quote.
    let mut high: Vec<&ScoredReview<'_>> = scored
        .iter()
        .filter(|item| item.review.raw_score_norm >= 85.0)
        .collect();
    high.sort_by(|a, b| {
        b.review
            .raw_score_norm
            .partial_cmp(&a.review.raw_score_norm)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut best_praise: Option<(usize, String, Quote)> = None;
    for item in high {
        let Some(href) = item.href else { continue };
        let Some(excerpt) = item.review.excerpt.as_deref() else { continue };
        if let Some((quality, phrase)) = short_phrase(excerpt, true, praise) {
            if best_praise.as_ref().is_none_or(|(q, _, _)| quality > *q) {
                best_praise = Some((
                    quality,
                    item.family.clone(),
                    Quote {
                        outlet_name: item.review.outlet_name.clone(),
                        phrase,
                        href: href.to_string(),
                    },
                ));
            }
        }
    }
    if let Some((_, family, quote)) = best_praise {
        used_families.insert(family);
        out.praise = Some(quote);
    }

    let mut low: Vec<&ScoredReview<'_>> = scored
        .iter()
        .filter(|item| item.review.raw_score_norm <= 80.0)
        .collect();
    low.sort_by(|a, b| {
        a.review
            .raw_score_norm
            .partial_cmp(&b.review.raw_score_norm)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut best_crit: Option<(usize, Quote)> = None;
    for item in low {
        if used_families.contains(&item.family) {
            continue;
        }
        let Some(href) = item.href else { continue };
        let Some(excerpt) = item.review.excerpt.as_deref() else { continue };
        if let Some((quality, phrase)) = short_phrase(excerpt, false, criticism) {
            if out
                .praise
                .as_ref()
                .is_some_and(|q| q.phrase == phrase || q.href == href)
            {
                continue;
            }
            if best_crit.as_ref().is_none_or(|(q, _)| quality > *q) {
                best_crit = Some((
                    quality,
                    Quote {
                        outlet_name: item.review.outlet_name.clone(),
                        phrase,
                        href: href.to_string(),
                    },
                ));
            }
        }
    }
    if let Some((_, quote)) = best_crit {
        out.criticism = Some(quote);
    }

    out
}

/// Returns `(quality, phrase)` only when the window itself contains a clear cue.
fn short_phrase(excerpt: &str, prefer_praise: bool, themes: &[String]) -> Option<(usize, String)> {
    let clean = excerpt.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.chars().count() < 20 {
        return None;
    }
    let cues: &[&str] = if prefer_praise { PRAISE_CUES } else { CRITICISM_CUES };
    let words: Vec<&str> = clean.split_whitespace().collect();
    if words.len() < 5 {
        return None;
    }

    let mut best: Option<(usize, String)> = None;
    let max_window = 18.min(words.len());
    for window in 6..=max_window {
        for start in 0..=words.len().saturating_sub(window) {
            let slice = &words[start..start + window];
            let candidate = slice.join(" ");
            let cand_lower = candidate.to_ascii_lowercase();
            let cue_hits = cues.iter().filter(|cue| cand_lower.contains(*cue)).count();
            if cue_hits == 0 {
                continue;
            }
            let mut score = cue_hits * 4;
            for theme in themes {
                let key = theme.split_whitespace().next().unwrap_or(theme);
                if cand_lower.contains(key) {
                    score += 2;
                }
            }
            // Prefer mid-sentence substance over bare openings like "If you own".
            if cand_lower.contains(" is ")
                || cand_lower.contains(" are ")
                || cand_lower.contains(" has ")
                || cand_lower.contains(" one of ")
            {
                score += 2;
            }
            // Prefer windows that finish a clause.
            if candidate.ends_with(['.', '!', '?']) {
                score += 3;
            }
            let mut phrase = candidate.trim().to_string();
            // Prefer a single sentence when the window crossed a terminator.
            if let Some(cut) = phrase.find(['.', '!', '?']) {
                let head = phrase[..=cut].trim();
                if head.split_whitespace().count() >= 5 {
                    phrase = head.to_string();
                    score += 2;
                }
            }
            while phrase.ends_with(['.', ',', ';', ':', '—', '-', '…', ' ']) {
                phrase.pop();
            }
            if !phrase_looks_complete(&phrase) {
                continue;
            }
            if phrase.chars().count() > 120 {
                continue;
            }
            if best.as_ref().is_none_or(|(s, _)| score > *s) {
                best = Some((score, phrase));
            }
        }
    }
    best.filter(|(score, _)| *score >= 4)
}

fn phrase_looks_complete(phrase: &str) -> bool {
    let words: Vec<&str> = phrase.split_whitespace().collect();
    if words.len() < 5 || words.len() > 18 {
        return false;
    }
    let last = words
        .last()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_ascii_lowercase())
        .unwrap_or_default();
    const BAD_ENDS: &[&str] = &[
        "a", "an", "the", "to", "of", "and", "or", "for", "with", "in", "on", "at", "by", "as",
        "is", "are", "be", "its", "it's", "this", "that", "if", "from", "it", "they", "he", "she",
        "we", "you", "my", "our", "their", "his", "her", "than", "then", "but", "so", "into",
        "about", "over", "under", "cannot", "can't", "won't", "don't", "doesn't", "which",
        "unforgettable", "awesome", "incredible", "outstanding",
    ];
    if BAD_ENDS.contains(&last.as_str()) {
        return false;
    }
    let lower = phrase.to_ascii_lowercase();
    // Reject thin platform/device asides that aren't evaluative.
    if lower.starts_with("if you own") || lower.starts_with("if you have") {
        return false;
    }
    true
}

fn theme_sets(scored: &[ScoredReview<'_>]) -> (Vec<String>, Vec<String>) {
    let mut praise_hits: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    let mut criticism_hits: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();

    for item in scored {
        let Some(excerpt) = item.review.excerpt.as_deref() else {
            continue;
        };
        let lower = excerpt.to_ascii_lowercase();
        let is_high = item.review.raw_score_norm >= 80.0;
        let is_low = item.review.raw_score_norm <= 75.0;
        let has_criticism_cue = CRITICISM_CUES.iter().any(|c| lower.contains(c));
        let has_praise_cue = PRAISE_CUES.iter().any(|c| lower.contains(c));

        for (label, needles) in THEMES {
            if !needles.iter().any(|n| lower.contains(n)) {
                continue;
            }
            // performance / repetition / camera skew critical when cued or low-scoring
            let critical_theme = matches!(
                *label,
                "performance" | "repetition" | "camera" | "difficulty"
            );
            if critical_theme || (is_low && has_criticism_cue) || (has_criticism_cue && !is_high) {
                if critical_theme || has_criticism_cue || is_low {
                    criticism_hits
                        .entry(*label)
                        .or_default()
                        .insert(item.family.clone());
                }
            }
            if is_high || has_praise_cue {
                if !critical_theme || has_praise_cue {
                    praise_hits
                        .entry(*label)
                        .or_default()
                        .insert(item.family.clone());
                }
            }
        }
    }

    let min_agree = if scored.len() >= 6 { 2 } else { 1 };
    let mut praise = ranked_themes(&praise_hits, min_agree);
    let mut criticism = ranked_themes(&criticism_hits, min_agree);

    // Don't list the same theme as both praise and criticism; keep the stronger side.
    let praise_set: BTreeSet<String> = praise.iter().cloned().collect();
    criticism.retain(|t| !praise_set.contains(t) || criticism_hits.get(t.as_str()).map(|s| s.len()).unwrap_or(0)
        > praise_hits.get(t.as_str()).map(|s| s.len()).unwrap_or(0));
    praise.retain(|t| {
        let p = praise_hits.get(t.as_str()).map(|s| s.len()).unwrap_or(0);
        let c = criticism_hits.get(t.as_str()).map(|s| s.len()).unwrap_or(0);
        p >= c
    });

    if praise.len() > 3 {
        praise.truncate(3);
    }
    if criticism.len() > 3 {
        criticism.truncate(3);
    }
    (praise, criticism)
}

fn ranked_themes(hits: &BTreeMap<&str, BTreeSet<String>>, min_agree: usize) -> Vec<String> {
    let mut rows: Vec<(&str, usize)> = hits
        .iter()
        .filter(|(_, families)| families.len() >= min_agree)
        .map(|(label, families)| (*label, families.len()))
        .collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    rows.into_iter()
        .map(|(label, _)| theme_phrase(label))
        .collect()
}

fn theme_phrase(label: &str) -> String {
    match label {
        "combat" => "combat".into(),
        "story" => "story and writing".into(),
        "characters" => "characters".into(),
        "world" => "world and setting".into(),
        "exploration" => "exploration".into(),
        "graphics" => "visuals".into(),
        "music" => "music and sound".into(),
        "gameplay" => "gameplay systems".into(),
        "atmosphere" => "atmosphere".into(),
        "performance" => "technical performance".into(),
        "repetition" => "repetition and grind".into(),
        "camera" => "camera work".into(),
        "length" => "campaign length".into(),
        "difficulty" => "difficulty".into(),
        "multiplayer" => "multiplayer".into(),
        "value" => "overall lasting value".into(),
        other => other.to_string(),
    }
}

fn prepare<'a>(reviews: &[&'a ReviewView]) -> Vec<ScoredReview<'a>> {
    reviews
        .iter()
        .map(|review| ScoredReview {
            family: outlet_family(&review.outlet_slug),
            href: review_href(review),
            review,
        })
        .collect()
}

/// Collapse regional editions so IGN Brasil / IGN AU do not inflate consensus.
pub(crate) fn outlet_family(slug: &str) -> String {
    for prefix in [
        "ign-",
        "eurogamer-",
        "gamespot-",
        "gamereactor-",
        "gamesradar-",
        "pc-gamer-",
        "kotaku-",
    ] {
        if let Some(rest) = slug.strip_prefix(prefix) {
            if !rest.is_empty() {
                return prefix.trim_end_matches('-').to_string();
            }
        }
    }
    slug.to_string()
}

fn review_href<'a>(review: &'a ReviewView) -> Option<&'a str> {
    if let Some(url) = review.review_url.as_deref() {
        if crate::db::openable_original(Some(url)) {
            return Some(url);
        }
    }
    if let Some(url) = review.archive_url.as_deref() {
        if crate::db::openable_archive(Some(url)) {
            return Some(url);
        }
    }
    None
}

fn score_band(score: f64) -> &'static str {
    if score >= 90.0 {
        "strongly favorable"
    } else if score >= 80.0 {
        "clearly favorable"
    } else if score >= 70.0 {
        "generally positive"
    } else if score >= 60.0 {
        "mixed-to-cool"
    } else {
        "largely critical"
    }
}

fn spread_phrase(spread: f64, count: usize) -> String {
    if count <= 1 {
        "with only one counted grade, spread is not yet measurable".into()
    } else if spread < 8.0 {
        format!(
            "the {}-point spread is tight, so outlets are largely aligned",
            round_score(spread)
        )
    } else if spread < 20.0 {
        format!(
            "the {}-point spread is moderate rather than extreme",
            round_score(spread)
        )
    } else if spread < 35.0 {
        format!(
            "the {}-point spread shows meaningful disagreement",
            round_score(spread)
        )
    } else {
        format!(
            "the {}-point spread is wide, with clear outliers among the listed grades",
            round_score(spread)
        )
    }
}

fn min_max(values: &[f64]) -> Option<(f64, f64)> {
    let mut iter = values.iter().copied().filter(|v| v.is_finite());
    let first = iter.next()?;
    let mut lo = first;
    let mut hi = first;
    for value in iter {
        lo = lo.min(value);
        hi = hi.max(value);
    }
    Some((lo, hi))
}

fn round_score(value: f64) -> i64 {
    value.round() as i64
}

fn slug_variant(title: &str) -> usize {
    title
        .bytes()
        .map(|b| b as usize)
        .fold(0usize, |acc, b| acc.wrapping_mul(31).wrapping_add(b))
}

fn word_count(text: &str) -> usize {
    text.split_whitespace().count()
}

fn strip_tags(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&quot;", "\"")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace('’', "'")
}

fn trim_to_words(text: &str, max_words: usize) -> String {
    let plain = strip_tags(text);
    if word_count(&plain) <= max_words {
        return text.to_string();
    }
    // Drop trailing paragraphs until within range, preferring full paragraphs.
    let mut parts: Vec<&str> = text.split("\n\n").collect();
    while parts.len() > 2 {
        let candidate = parts[..parts.len() - 1].join("\n\n");
        if word_count(&strip_tags(&candidate)) <= max_words {
            return candidate;
        }
        parts.pop();
    }
    text.to_string()
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::ReviewView;

    fn review(slug: &str, name: &str, norm: f64, excerpt: &str, url: &str) -> ReviewView {
        ReviewView {
            outlet_slug: slug.into(),
            outlet_name: name.into(),
            raw_score: Some(norm),
            scale_max: Some(100.0),
            raw_score_norm: norm,
            z_score: 0.0,
            excerpt: Some(excerpt.into()),
            review_url: Some(url.into()),
            archive_url: None,
            verifiable: true,
            platforms: vec![],
            outlet_n: 1,
            mu: 0.0,
            sigma: 0.0,
            mu_prime: 0.0,
            sigma_prime: 0.0,
            reviewed_on: None,
            reviewer: None,
        }
    }

    #[test]
    fn empty_state_is_short_and_honest() {
        let html = critics_say_section("ARK 2", None, &[]);
        assert!(html.contains("What critics say about ARK 2"));
        assert!(html.contains("no critic consensus"));
        assert!(!html.contains("worth it"));
        let words = word_count(&strip_tags(&html));
        assert!(words < 80, "{words}");
    }

    #[test]
    fn consensus_uses_only_provided_review_urls() {
        let a = review(
            "ign",
            "IGN",
            100.0,
            "Outstanding characters, a brilliant world, and awesome combat come together to form an unforgettable adventure.",
            "https://www.ign.com/articles/god-of-war-review",
        );
        let b = review(
            "paste-magazine",
            "Paste Magazine",
            75.0,
            "The story's biggest problem is that it attempts something that can't really be done.",
            "https://www.pastemagazine.com/articles/god-of-war",
        );
        let c = review(
            "ign-brasil",
            "IGN Brasil",
            95.0,
            "Brilliant combat and an unforgettable story mark this adventure.",
            "https://br.ign.com/god-of-war",
        );
        let scored = vec![&a, &b, &c];
        let html = critics_say_section("God of War", Some(93.0), &scored);
        assert!(html.contains("What critics say about God of War"));
        let plain = strip_tags(&html);
        let words = word_count(&plain);
        assert!((120..=220).contains(&words), "{words} words: {plain}");
        assert!(
            html.contains("outlet families") || html.contains("verifiable critic"),
            "{html}"
        );
        assert!(
            html.contains("Outstanding characters")
                || html.contains("unforgettable")
                || html.contains("brilliant"),
            "expected a substance praise quote: {plain}"
        );
        assert!(!html.contains("If you own a PS4"));
        assert!(!html.contains("God of War is a,”"));
        if html.contains("ign.com/articles/god-of-war-review") {
            assert!(html.contains("https://www.ign.com/articles/god-of-war-review"));
        }
        if html.contains("pastemagazine.com") {
            assert!(html.contains("https://www.pastemagazine.com/articles/god-of-war"));
        }
        assert!(!html.contains("https://example.com/not-on-page"));
    }

    #[test]
    fn outlet_family_collapses_regional_aliases() {
        assert_eq!(outlet_family("ign-brasil"), "ign");
        assert_eq!(outlet_family("eurogamer-poland"), "eurogamer");
        assert_eq!(outlet_family("gamespot"), "gamespot");
    }

    #[test]
    fn titles_differ_for_scored_and_empty() {
        let scored = game_document_title("Due Process", Some(80.0), 4);
        let empty = game_document_title("Due Process", None, 0);
        assert_ne!(scored, empty);
        assert!(scored.contains("SourceCritic score 80"));
        assert!(empty.contains("no SourceCritic score yet"));
    }

    #[test]
    fn meta_skips_year_when_title_already_has_paren_year() {
        assert!(title_ends_with_paren_year("God of War (2005)"));
        assert!(title_ends_with_paren_year("Jet Set Radio (2000)"));
        assert!(!title_ends_with_paren_year("Cyberpunk 2077"));
        assert!(!title_ends_with_paren_year("F1 Manager 2022"));
        assert!(!title_ends_with_paren_year("Let's Sing 2027"));
        let review = review("ign", "IGN", 90.0, "Great.", "https://ign.com/articles/gow");
        let gow = game_meta_description(
            "God of War (2005)",
            Some(2005),
            &["PlayStation 2".into()],
            Some(90.0),
            2,
            &[&review, &review],
        );
        assert!(gow.starts_with("God of War (2005) reviews:"), "{gow}");
        assert!(!gow.contains("(2005) (2005)"), "{gow}");
        let cyber = game_meta_description(
            "Cyberpunk 2077",
            Some(2020),
            &["PC".into()],
            Some(80.0),
            2,
            &[&review, &review],
        );
        assert!(cyber.starts_with("Cyberpunk 2077 (2020) reviews:"), "{cyber}");
    }

    #[test]
    fn singular_count_labels_and_single_grade_meta() {
        assert_eq!(count_label(1, "review", "reviews"), "1 review");
        assert_eq!(count_label(2, "review", "reviews"), "2 reviews");
        assert_eq!(
            count_label(1, "verifiable critic", "verifiable critics"),
            "1 verifiable critic"
        );
        let title = game_document_title("Goat of Duty", Some(72.0), 1);
        assert!(title.contains("1 verifiable critic"), "{title}");
        assert!(!title.contains("1 verifiable critics"), "{title}");
        let one = review("ign", "IGN", 70.0, "Ok.", "https://ign.com/articles/goat");
        let meta = game_meta_description(
            "Goat of Duty",
            Some(2019),
            &["PC".into()],
            Some(72.0),
            1,
            &[&one],
        );
        assert!(meta.contains("1 verifiable critic"), "{meta}");
        assert!(meta.contains("Critic grade: 70."), "{meta}");
        assert!(!meta.contains("span 70–70"), "{meta}");
        let low = review("ign", "IGN", 60.0, "Low.", "https://ign.com/articles/wide");
        let high = review(
            "gamespot",
            "GameSpot",
            80.0,
            "High.",
            "https://gamespot.com/reviews/wide",
        );
        let span = game_meta_description(
            "Wide",
            Some(2020),
            &[],
            Some(70.0),
            2,
            &[&low, &high],
        );
        assert!(span.contains("2 verifiable critics"), "{span}");
        assert!(span.contains("Critic grades span 60–80."), "{span}");
    }
}
