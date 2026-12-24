(function () {
  "use strict";

  var TURNSTILE_SRC =
    "https://challenges.cloudflare.com/turnstile/v0/api.js?render=explicit";
  var REVIEW_MIN = 10;
  var REVIEW_MAX = 2000;
  var COMMENT_MIN = 2;
  var COMMENT_MAX = 800;
  var SOURCE_SEAL_MIN_SCORE = 90;
  var SOURCE_SEAL_MIN_REVIEWS = 10;
  var SOURCE_SEAL_TITLE =
    "Source Seal: 90+ from both critics and players (10+ reviews each)";

  var ERRORS = {
    unauthorized: "Your session expired. Sign in again.",
    forbidden: "You can't do that.",
    not_found: "That review is no longer available.",
    rate_limited: "You're commenting too fast. Wait a minute and try again.",
    turnstile_failed: "The anti-spam check failed. Try it again.",
    missing_turnstile_token: "Complete the anti-spam check first.",
    score_must_be_integer: "Score must be a whole number from 0 to 100.",
    score_out_of_range: "Score must be between 0 and 100.",
    body_too_short: "Your text is too short.",
    body_too_long: "Your text is too long.",
    invalid_platform: "Choose a valid platform.",
    invalid_slug: "This game can't take user reviews.",
    "This review was hidden by a moderator and cannot be republished.":
      "This review was hidden by a moderator and cannot be republished.",
  };

  var root = document.getElementById("user-reviews");
  if (!root) return;

  var apiBase = (root.getAttribute("data-api-base") || "").replace(/\/+$/, "");
  var slug = root.getAttribute("data-game-slug") || "";
  var siteKey = root.getAttribute("data-turnstile-sitekey") || "";
  var body = root.querySelector(".ur-body");
  if (!apiBase || !slug || !body) return;

  var platforms = [];
  var platformLabels = {};
  try {
    var parsedPlatforms = JSON.parse(root.getAttribute("data-game-platforms") || "[]");
    if (Array.isArray(parsedPlatforms)) {
      parsedPlatforms.forEach(function (item) {
        if (item && typeof item.key === "string" && typeof item.label === "string") {
          platforms.push({ key: item.key, label: item.label });
          platformLabels[item.key] = item.label;
        }
      });
    }
  } catch (_e) {}

  var state = { me: null, data: null, expanded: {}, platformFilter: "all", editing: false };
  var turnstilePromise = null;

  var tablist = document.getElementById("reviews-tablist");
  var tabCritics = document.getElementById("tab-critics");
  var tabUsers = document.getElementById("tab-users");
  var tabUsersCount = document.getElementById("tab-users-count");
  var panelCritics = document.getElementById("panel-critics");
  var panelUnscored = document.getElementById("unscored-reviews");
  var heroUser = document.getElementById("hero-user-score");

  function activateTab(name, scroll) {
    var showUsers = name === "users";
    if (tabCritics) tabCritics.setAttribute("aria-selected", showUsers ? "false" : "true");
    if (tabUsers) tabUsers.setAttribute("aria-selected", showUsers ? "true" : "false");
    if (panelCritics) panelCritics.hidden = showUsers;
    if (panelUnscored) panelUnscored.hidden = showUsers;
    root.hidden = !showUsers;
    if (scroll && tablist) {
      tablist.scrollIntoView({ behavior: "smooth", block: "start" });
    }
  }

  function hashTargetsUsers() {
    var h = window.location.hash || "";
    return h === "#user-reviews" || h.indexOf("#user-review-") === 0;
  }

  if (tabCritics) {
    tabCritics.addEventListener("click", function () {
      activateTab("critics", false);
      if (hashTargetsUsers() && window.history && window.history.replaceState) {
        window.history.replaceState(null, "", window.location.pathname + window.location.search);
      }
    });
  }
  if (tabUsers) {
    tabUsers.addEventListener("click", function () {
      activateTab("users", false);
      if (window.history && window.history.replaceState) {
        window.history.replaceState(
          null,
          "",
          window.location.pathname + window.location.search + "#user-reviews",
        );
      }
    });
  }
  if (tablist) {
    tablist.addEventListener("keydown", function (event) {
      if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
      event.preventDefault();
      var next = document.activeElement === tabCritics ? "users" : "critics";
      activateTab(next, false);
      var focusTarget = next === "users" ? tabUsers : tabCritics;
      if (focusTarget) focusTarget.focus();
    });
  }
  if (heroUser) {
    var heroCta = heroUser.querySelector('a[href="#user-reviews"]');
    if (heroCta) {
      heroCta.addEventListener("click", function (event) {
        event.preventDefault();
        activateTab("users", true);
        if (window.history && window.history.replaceState) {
          window.history.replaceState(
            null,
            "",
            window.location.pathname + window.location.search + "#user-reviews",
          );
        }
      });
    }
  }
  var TOKEN_KEY = "sc_session_token";

  function getStoredToken() {
    try {
      return window.localStorage.getItem(TOKEN_KEY) || "";
    } catch (_e) {
      return "";
    }
  }

  function setStoredToken(token) {
    try {
      window.localStorage.setItem(TOKEN_KEY, token);
    } catch (_e) {}
  }

  function clearStoredToken() {
    try {
      window.localStorage.removeItem(TOKEN_KEY);
    } catch (_e) {}
  }

  function consumeAuthHash() {
    var h = window.location.hash || "";
    if (h.indexOf("#sc_auth=") !== 0) return false;
    var params = new URLSearchParams(h.slice(1));
    var token = params.get("sc_auth");
    if (token) setStoredToken(token);
    if (window.history && window.history.replaceState) {
      window.history.replaceState(
        null,
        "",
        window.location.pathname + window.location.search + "#user-reviews",
      );
    }
    return true;
  }

  window.addEventListener("hashchange", function () {
    if (hashTargetsUsers()) activateTab("users", true);
  });
  if (consumeAuthHash() || hashTargetsUsers()) {
    activateTab("users", false);
  }

  function el(tag, className, text) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = String(text);
    return node;
  }

  function api(path, options) {
    var init = Object.assign({ credentials: "include" }, options || {});
    init.headers = Object.assign({ Accept: "application/json" }, init.headers || {});
    var token = getStoredToken();
    if (token && !init.headers.Authorization) {
      init.headers.Authorization = "Bearer " + token;
    }
    if (init.json !== undefined) {
      init.headers["Content-Type"] = "application/json";
      init.body = JSON.stringify(init.json);
      delete init.json;
    }
    return fetch(apiBase + path, init).then(function (res) {
      return res
        .json()
        .catch(function () {
          return {};
        })
        .then(function (payload) {
          if (!res.ok) {
            if (res.status === 401) clearStoredToken();
            var error = new Error((payload && payload.error) || "http_" + res.status);
            error.status = res.status;
            throw error;
          }
          return payload;
        });
    });
  }

  function errorText(error) {
    var code = error && error.message;
    if (code && ERRORS[code]) return ERRORS[code];
    if (error instanceof TypeError) return "Couldn't reach the review server. Try again later.";
    return "Something went wrong. Try again.";
  }

  function signInUrl() {
    var back = window.location.href.split("#")[0] + "#user-reviews";
    return apiBase + "/auth/google?return_to=" + encodeURIComponent(back);
  }

  function formatDate(value) {
    if (!value) return "";
    var iso = /Z$|[+-]\d\d:?\d\d$/.test(value) ? value : value.replace(" ", "T") + "Z";
    var date = new Date(iso);
    if (isNaN(date.getTime())) return "";
    return date.toLocaleDateString(undefined, {
      year: "numeric",
      month: "short",
      day: "numeric",
    });
  }

  function plural(n, one, many) {
    return n + " " + (n === 1 ? one : many);
  }

  function avatar(author) {
    var url = author && author.avatar_url;
    if (url && /^https:\/\//.test(url)) {
      var img = el("img", "ur-avatar");
      img.src = url;
      img.alt = "";
      img.width = 32;
      img.height = 32;
      img.loading = "lazy";
      img.referrerPolicy = "no-referrer";
      return img;
    }
    var name = (author && author.display_name) || "?";
    var fallback = el("span", "ur-avatar ur-avatar-fallback", name.trim().charAt(0).toUpperCase());
    fallback.setAttribute("aria-hidden", "true");
    return fallback;
  }

  function scoreBadge(value, extraClass) {
    var badge = el("span", "ur-score" + (extraClass ? " " + extraClass : ""));
    badge.textContent = value === null || value === undefined ? "—" : String(value);
    return badge;
  }

  function message(target, text, isError) {
    target.textContent = text || "";
    target.classList.toggle("ur-error", Boolean(isError));
    target.hidden = !text;
  }

  // Turnstile tokens are single-use, so each form resets its widget after a submit.
  function loadTurnstile() {
    if (window.turnstile) return Promise.resolve(window.turnstile);
    if (turnstilePromise) return turnstilePromise;
    turnstilePromise = new Promise(function (resolve, reject) {
      var script = document.createElement("script");
      script.src = TURNSTILE_SRC;
      script.async = true;
      script.defer = true;
      script.onload = function () {
        if (window.turnstile) resolve(window.turnstile);
        else reject(new Error("turnstile_unavailable"));
      };
      script.onerror = function () {
        turnstilePromise = null;
        reject(new Error("turnstile_unavailable"));
      };
      document.head.appendChild(script);
    });
    return turnstilePromise;
  }

  function turnstileSlot(form) {
    var holder = el("div", "ur-turnstile");
    var widgetId = null;
    var token = "";
    var rendering = null;

    function ensure() {
      if (widgetId !== null) return Promise.resolve();
      if (rendering) return rendering;
      rendering = loadTurnstile().then(function (turnstile) {
        widgetId = turnstile.render(holder, {
          sitekey: siteKey,
          size: "flexible",
          callback: function (value) {
            token = value;
          },
          "expired-callback": function () {
            token = "";
          },
          "error-callback": function () {
            token = "";
          },
        });
      });
      rendering.catch(function () {
        rendering = null;
      });
      return rendering;
    }

    form.addEventListener("focusin", function () {
      ensure().catch(function () {});
    });

    function current() {
      if (token) return token;
      if (widgetId !== null && window.turnstile) {
        return window.turnstile.getResponse(widgetId) || "";
      }
      return "";
    }

    return {
      node: holder,
      ensure: ensure,
      token: function () {
        return new Promise(function (resolve) {
          var waited = 0;
          (function poll() {
            var value = current();
            if (value || waited >= 8000) return resolve(value);
            waited += 250;
            setTimeout(poll, 250);
          })();
        });
      },
      reset: function () {
        token = "";
        if (widgetId !== null && window.turnstile) window.turnstile.reset(widgetId);
      },
    };
  }

  function counter(field, max) {
    var out = el("span", "ur-counter");
    function update() {
      out.textContent = field.value.trim().length + " / " + max;
    }
    field.addEventListener("input", update);
    update();
    return out;
  }

  function submitWithTurnstile(slot, status, send) {
    var sent = false;
    return slot
      .ensure()
      .then(function () {
        return slot.token();
      })
      .then(function (token) {
        if (!token) {
          message(status, ERRORS.missing_turnstile_token, true);
          return null;
        }
        sent = true;
        return send(token);
      })
      .catch(function (error) {
        if (error && error.message === "turnstile_unavailable") {
          message(status, "The anti-spam check couldn't load. Disable blockers for challenges.cloudflare.com and retry.", true);
        } else {
          message(status, errorText(error), true);
        }
        return null;
      })
      .then(function (result) {
        if (sent) slot.reset();
        return result;
      });
  }

  function summary(data) {
    var bar = el("div", "ur-summary");
    var count = data.count || 0;
    if (count === 0) {
      bar.appendChild(scoreBadge(null, "ur-score-empty"));
      var empty = el("div", "ur-summary-copy");
      empty.appendChild(el("span", "ur-summary-label", "User score"));
      empty.appendChild(el("span", "ur-summary-meta", "No user reviews yet"));
      bar.appendChild(empty);
      return bar;
    }
    bar.appendChild(scoreBadge(data.average, data.provisional ? "ur-score-provisional" : ""));
    var copy = el("div", "ur-summary-copy");
    copy.appendChild(el("span", "ur-summary-label", "User score"));
    var meta = el("span", "ur-summary-meta", "out of 100 · " + plural(count, "review", "reviews"));
    if (data.provisional) meta.appendChild(el("span", "provisional", "Provisional"));
    copy.appendChild(meta);
    bar.appendChild(copy);
    return bar;
  }

  function accountBar() {
    var bar = el("div", "ur-account");
    if (!state.me) {
      var link = el("a", "ur-signin", "Sign in with Google to write a review");
      link.href = signInUrl();
      link.rel = "nofollow";
      bar.appendChild(link);
      return bar;
    }
    var who = el("span", "ur-who");
    who.appendChild(avatar(state.me));
    who.appendChild(el("span", "", "Signed in as"));
    who.appendChild(el("strong", "", state.me.display_name));
    bar.appendChild(who);
    var out = el("button", "ur-btn ur-btn-quiet", "Sign out");
    out.type = "button";
    out.addEventListener("click", function () {
      out.disabled = true;
      api("/auth/logout", { method: "POST" })
        .catch(function () {})
        .then(function () {
          clearStoredToken();
          state.me = null;
          state.editing = false;
          return refresh();
        });
    });
    bar.appendChild(out);
    return bar;
  }

  function reviewForm(mine) {
    var form = el("form", "ur-form" + (mine ? " ur-form-edit" : ""));
    form.noValidate = true;
    form.appendChild(el("h3", "", mine ? "Edit your review" : "Write a review"));

    var topRow = el("div", "ur-form-row");

    var scoreRow = el("label", "ur-field ur-field-score");
    scoreRow.appendChild(el("span", "", "Score (0–100)"));
    var score = el("input");
    score.type = "number";
    score.name = "score";
    score.min = "0";
    score.max = "100";
    score.step = "1";
    score.inputMode = "numeric";
    score.required = true;
    if (mine) score.value = String(mine.score);
    scoreRow.appendChild(score);
    topRow.appendChild(scoreRow);

    var platformSelect = null;
    if (platforms.length > 0) {
      var platRow = el("label", "ur-field ur-field-platform");
      platRow.appendChild(el("span", "", "Platform / port"));
      platformSelect = el("select");
      platformSelect.name = "platform";
      var emptyOpt = el("option", "", "Not specified");
      emptyOpt.value = "";
      platformSelect.appendChild(emptyOpt);
      platforms.forEach(function (item) {
        var opt = el("option", "", item.label);
        opt.value = item.key;
        platformSelect.appendChild(opt);
      });
      if (mine && mine.platform) {
        if (!platformLabels[mine.platform]) {
          var customOpt = el("option", "", mine.platform);
          customOpt.value = mine.platform;
          platformSelect.appendChild(customOpt);
        }
        platformSelect.value = mine.platform;
      } else if (!mine && platforms.length === 1) {
        platformSelect.value = platforms[0].key;
      }
      platRow.appendChild(platformSelect);
      topRow.appendChild(platRow);
    }

    form.appendChild(topRow);

    var textRow = el("label", "ur-field");
    textRow.appendChild(el("span", "", "Review"));
    var text = el("textarea");
    text.name = "body";
    text.rows = 5;
    text.maxLength = REVIEW_MAX;
    text.required = true;
    text.placeholder = "What worked, what didn't? (" + REVIEW_MIN + "–" + REVIEW_MAX + " characters)";
    if (mine) text.value = mine.body;
    textRow.appendChild(text);
    form.appendChild(textRow);

    var slot = turnstileSlot(form);
    form.appendChild(slot.node);

    var actions = el("div", "ur-form-actions");
    var buttons = el("div", "ur-form-buttons");
    var submit = el("button", "ur-btn", mine ? "Save changes" : "Post review");
    submit.type = "submit";
    buttons.appendChild(submit);
    if (mine) {
      var cancel = el("button", "ur-btn ur-btn-quiet", "Cancel");
      cancel.type = "button";
      cancel.addEventListener("click", function () {
        state.editing = false;
        render();
      });
      buttons.appendChild(cancel);
    }
    actions.appendChild(buttons);
    actions.appendChild(counter(text, REVIEW_MAX));
    form.appendChild(actions);

    var status = el("p", "ur-status");
    status.setAttribute("role", "status");
    status.hidden = true;
    form.appendChild(status);

    form.addEventListener("submit", function (event) {
      event.preventDefault();
      var value = Number(score.value);
      if (score.value === "" || !Number.isInteger(value) || value < 0 || value > 100) {
        message(status, ERRORS.score_out_of_range, true);
        score.focus();
        return;
      }
      var trimmed = text.value.trim();
      if (trimmed.length < REVIEW_MIN || trimmed.length > REVIEW_MAX) {
        message(status, "Write between " + REVIEW_MIN + " and " + REVIEW_MAX + " characters.", true);
        text.focus();
        return;
      }
      submit.disabled = true;
      message(status, "Saving…", false);
      submitWithTurnstile(slot, status, function (token) {
        var payload = { score: value, body: trimmed, turnstile_token: token };
        if (platformSelect) {
          payload.platform = platformSelect.value || null;
        }
        return api("/games/" + encodeURIComponent(slug) + "/reviews/me", {
          method: "PUT",
          json: payload,
        });
      }).then(function (result) {
        submit.disabled = false;
        if (result) {
          state.editing = false;
          return refresh("Review saved.");
        }
      });
    });

    return form;
  }

  function canModerate(authorId) {
    return Boolean(state.me) && (state.me.id === authorId || state.me.role === "admin");
  }

  function removeButton(authorId, path, noun) {
    var own = state.me && state.me.id === authorId;
    var button = el("button", "ur-btn ur-btn-quiet ur-btn-danger", own ? "Delete" : "Hide");
    button.type = "button";
    button.addEventListener("click", function () {
      var question = own ? "Delete your " + noun + "?" : "Hide this " + noun + " from the page?";
      if (!window.confirm(question)) return;
      button.disabled = true;
      api(path, { method: "DELETE" })
        .then(function () {
          return refresh(own ? "Deleted." : "Hidden.");
        })
        .catch(function (error) {
          button.disabled = false;
          window.alert(errorText(error));
        });
    });
    return button;
  }

  function helpfulButton(review) {
    var button = el("button", "ur-btn ur-btn-quiet ur-helpful");
    button.type = "button";
    function paint(voted, count) {
      button.textContent = "Helpful (" + count + ")";
      button.setAttribute("aria-pressed", voted ? "true" : "false");
    }
    paint(Boolean(review.viewer_voted), review.votes_count || 0);
    if (!state.me) {
      button.disabled = true;
      button.title = "Sign in to mark reviews as helpful";
      return button;
    }
    button.addEventListener("click", function () {
      button.disabled = true;
      api("/reviews/" + encodeURIComponent(review.id) + "/vote", { method: "POST" })
        .then(function (result) {
          review.viewer_voted = result.voted;
          review.votes_count = result.votes_count;
          paint(result.voted, result.votes_count);
        })
        .catch(function (error) {
          window.alert(errorText(error));
        })
        .then(function () {
          button.disabled = false;
        });
    });
    return button;
  }

  function commentItem(comment) {
    var item = el("li", "ur-comment");
    var head = el("div", "ur-comment-head");
    head.appendChild(avatar(comment.author));
    head.appendChild(el("strong", "", comment.author.display_name));
    head.appendChild(el("time", "ur-date", formatDate(comment.created_at)));
    if (canModerate(comment.author.id)) {
      head.appendChild(removeButton(comment.author.id, "/comments/" + encodeURIComponent(comment.id), "comment"));
    }
    item.appendChild(head);
    item.appendChild(el("p", "ur-text", comment.body));
    return item;
  }

  function commentForm(review) {
    var form = el("form", "ur-form ur-comment-form");
    form.noValidate = true;
    var label = el("label", "ur-field");
    label.appendChild(el("span", "ur-visually-hidden", "Reply"));
    var text = el("textarea");
    text.rows = 2;
    text.maxLength = COMMENT_MAX;
    text.placeholder = "Write a reply…";
    label.appendChild(text);
    form.appendChild(label);
    var slot = turnstileSlot(form);
    form.appendChild(slot.node);
    var actions = el("div", "ur-form-actions");
    var submit = el("button", "ur-btn", "Reply");
    submit.type = "submit";
    actions.appendChild(submit);
    actions.appendChild(counter(text, COMMENT_MAX));
    form.appendChild(actions);
    var status = el("p", "ur-status");
    status.setAttribute("role", "status");
    status.hidden = true;
    form.appendChild(status);

    form.addEventListener("submit", function (event) {
      event.preventDefault();
      var trimmed = text.value.trim();
      if (trimmed.length < COMMENT_MIN || trimmed.length > COMMENT_MAX) {
        message(status, "Write between " + COMMENT_MIN + " and " + COMMENT_MAX + " characters.", true);
        text.focus();
        return;
      }
      submit.disabled = true;
      message(status, "Posting…", false);
      submitWithTurnstile(slot, status, function (token) {
        return api("/reviews/" + encodeURIComponent(review.id) + "/comments", {
          method: "POST",
          json: { body: trimmed, turnstile_token: token },
        });
      }).then(function (result) {
        submit.disabled = false;
        if (result) {
          state.expanded[review.id] = true;
          return refresh();
        }
      });
    });
    return form;
  }

  function reviewCard(review) {
    var card = el("article", "ur-card");
    card.id = "user-review-" + review.id;

    var head = el("div", "ur-card-head");
    var who = el("div", "ur-author");
    who.appendChild(avatar(review.author));
    var names = el("div", "ur-author-copy");
    var nameLine = el("span", "");
    nameLine.appendChild(el("strong", "", review.author.display_name));
    if (review.platform) {
      nameLine.appendChild(
        el("span", "ur-platform-badge", platformLabels[review.platform] || review.platform),
      );
    }
    names.appendChild(nameLine);
    var dateLine = el("span", "ur-date-line");
    var date = el("time", "ur-date", formatDate(review.created_at));
    if (review.created_at) date.dateTime = review.created_at.replace(" ", "T") + "Z";
    dateLine.appendChild(date);
    if (review.updated_at && review.created_at && review.updated_at !== review.created_at) {
      dateLine.appendChild(el("span", "ur-edited", "(edited)"));
    }
    names.appendChild(dateLine);
    who.appendChild(names);
    head.appendChild(who);
    head.appendChild(scoreBadge(review.score));
    card.appendChild(head);

    var mine = state.data && state.data.my_review;
    var ownVisible =
      Boolean(state.me) &&
      review.author &&
      review.author.id === state.me.id &&
      mine &&
      mine.id === review.id &&
      mine.status !== "hidden";
    var editing = Boolean(ownVisible && state.editing);

    if (editing) {
      card.appendChild(reviewForm(mine));
    } else {
      card.appendChild(el("p", "ur-text", review.body));
    }

    var comments = review.comments || [];
    var actions = el("div", "ur-actions");
    actions.appendChild(helpfulButton(review));
    var toggle = el("button", "ur-btn ur-btn-quiet", "Comments (" + comments.length + ")");
    toggle.type = "button";
    actions.appendChild(toggle);
    if (ownVisible && !editing) {
      var edit = el("button", "ur-btn ur-btn-quiet", "Edit");
      edit.type = "button";
      edit.addEventListener("click", function () {
        state.editing = true;
        render();
        var form = document.getElementById("user-review-" + review.id);
        if (form) {
          var field = form.querySelector("textarea, input, select");
          if (field) field.focus();
        }
      });
      actions.appendChild(edit);
    }
    if (canModerate(review.author.id)) {
      actions.appendChild(removeButton(review.author.id, "/reviews/" + encodeURIComponent(review.id), "review"));
    }
    card.appendChild(actions);

    var thread = el("div", "ur-thread");
    var threadId = "user-review-thread-" + review.id;
    thread.id = threadId;
    toggle.setAttribute("aria-controls", threadId);
    if (comments.length) {
      var list = el("ul", "ur-comments");
      comments.forEach(function (comment) {
        list.appendChild(commentItem(comment));
      });
      thread.appendChild(list);
    } else {
      thread.appendChild(el("p", "ur-muted", "No comments yet."));
    }
    if (state.me) {
      thread.appendChild(commentForm(review));
    } else {
      var join = el("a", "ur-signin-inline", "Sign in to reply");
      join.href = signInUrl();
      join.rel = "nofollow";
      thread.appendChild(join);
    }
    var open = Boolean(state.expanded[review.id]);
    thread.hidden = !open;
    toggle.setAttribute("aria-expanded", open ? "true" : "false");
    toggle.addEventListener("click", function () {
      var next = thread.hidden;
      thread.hidden = !next;
      state.expanded[review.id] = next;
      toggle.setAttribute("aria-expanded", next ? "true" : "false");
    });
    card.appendChild(thread);
    return card;
  }

  function hideSourceSeal() {
    var seal = document.getElementById("source-seal");
    if (!seal) return;
    seal.hidden = true;
    seal.textContent = "";
    seal.removeAttribute("title");
  }

  function attrNumber(name) {
    var raw = root.getAttribute(name);
    if (raw === null || raw === "") return NaN;
    return Number(raw);
  }

  function syncSourceSeal(data) {
    var seal = document.getElementById("source-seal");
    if (!seal) return;
    var criticScore = attrNumber("data-critic-score");
    var criticCount = attrNumber("data-critic-count");
    var userAverage = data && typeof data.average === "number" ? data.average : NaN;
    var userCount = data && typeof data.count === "number" ? data.count : 0;
    var earned =
      Number.isFinite(criticScore) &&
      criticScore >= SOURCE_SEAL_MIN_SCORE &&
      Number.isFinite(criticCount) &&
      criticCount >= SOURCE_SEAL_MIN_REVIEWS &&
      Number.isFinite(userAverage) &&
      userAverage >= SOURCE_SEAL_MIN_SCORE &&
      userCount >= SOURCE_SEAL_MIN_REVIEWS;
    if (!earned) {
      hideSourceSeal();
      return;
    }
    seal.hidden = false;
    seal.textContent = "Source Seal";
    seal.title = SOURCE_SEAL_TITLE;
  }

  function syncHeroAndTab(data) {
    var count = (data && data.count) || 0;
    if (tabUsersCount) {
      tabUsersCount.textContent = " (" + count + ")";
    }
    syncSourceSeal(data);
    if (!heroUser) return;
    var valEl = heroUser.querySelector("[data-hero-user-value]");
    var metaEl = heroUser.querySelector("[data-hero-user-meta]");
    if (count === 0) {
      if (valEl) {
        valEl.textContent = "—";
        valEl.classList.add("is-empty");
      }
      if (metaEl) metaEl.textContent = "No user score yet";
      return;
    }
    if (valEl) {
      valEl.textContent = String(data.average);
      valEl.classList.remove("is-empty");
    }
    if (metaEl) {
      metaEl.textContent = plural(count, "review", "reviews");
      if (data.provisional) {
        metaEl.appendChild(el("span", "provisional", "Provisional"));
      }
    }
  }

  function render(flash) {
    var data = state.data;
    syncHeroAndTab(data);
    var frag = document.createDocumentFragment();
    frag.appendChild(summary(data));
    frag.appendChild(accountBar());
    if (flash) {
      var note = el("p", "ur-flash", flash);
      note.setAttribute("role", "status");
      frag.appendChild(note);
    }
    var mine = data.my_review;
    if (state.me && mine && mine.status === "hidden") {
      frag.appendChild(el("p", "ur-note", "Your review was hidden by a moderator."));
    } else if (state.me && !mine) {
      frag.appendChild(reviewForm(null));
    }
    var reviews = data.reviews || [];
    if (reviews.length) {
      var hasTagged = reviews.some(function (r) {
        return Boolean(r.platform);
      });
      if (platforms.length > 1 && hasTagged) {
        var filterBar = el("div", "ur-port-filter");
        filterBar.setAttribute("role", "group");
        filterBar.setAttribute("aria-label", "Filter user reviews by platform");
        var options = [{ key: "all", label: "All (" + reviews.length + ")" }];
        platforms.forEach(function (item) {
          var n = reviews.filter(function (r) {
            return r.platform === item.key;
          }).length;
          if (n > 0) {
            options.push({ key: item.key, label: item.label + " (" + n + ")" });
          }
        });
        if (
          state.platformFilter !== "all" &&
          !options.some(function (o) {
            return o.key === state.platformFilter;
          })
        ) {
          state.platformFilter = "all";
        }
        options.forEach(function (opt) {
          var chip = el("button", "ur-btn ur-btn-quiet", opt.label);
          chip.type = "button";
          chip.setAttribute(
            "aria-pressed",
            state.platformFilter === opt.key ? "true" : "false",
          );
          chip.addEventListener("click", function () {
            state.platformFilter = opt.key;
            render();
          });
          filterBar.appendChild(chip);
        });
        frag.appendChild(filterBar);
      } else {
        state.platformFilter = "all";
      }

      var visibleReviews =
        state.platformFilter === "all"
          ? reviews
          : reviews.filter(function (r) {
              if (mine && r.id === mine.id) return true;
              return r.platform === state.platformFilter;
            });

      var list = el("div", "ur-list");
      visibleReviews.forEach(function (review) {
        list.appendChild(reviewCard(review));
      });
      frag.appendChild(list);
    } else if (!state.me) {
      frag.appendChild(el("p", "ur-muted", "Be the first to share what you thought."));
    }
    body.replaceChildren(frag);
    root.setAttribute("data-state", "ready");
  }

  function unavailable() {
    hideSourceSeal();
    body.replaceChildren(el("p", "ur-muted", "User reviews are unavailable right now."));
    root.setAttribute("data-state", "error");
  }

  function refresh(flash) {
    var reviewsPath = "/games/" + encodeURIComponent(slug) + "/reviews";
    return Promise.all([
      api("/auth/me").catch(function () {
        return { user: null };
      }),
      api(reviewsPath),
    ])
      .then(function (results) {
        state.me = (results[0] && results[0].user) || null;
        state.data = results[1];
        render(flash);
      })
      .catch(unavailable);
  }

  refresh();
})();
