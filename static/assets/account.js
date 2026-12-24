(function () {
  "use strict";

  var TOKEN_KEY = "sc_session_token";
  var NAME_MIN = 2;
  var NAME_MAX = 40;

  var ERRORS = {
    unauthorized: "Your session expired. Sign in again.",
    forbidden: "You can't do that.",
    not_found: "That review is no longer available.",
    display_name_must_be_string: "Enter a display name.",
    display_name_invalid: "Display name contains invalid characters.",
    display_name_too_short: "Display name must be at least 2 characters.",
    display_name_too_long: "Display name must be 40 characters or fewer.",
    confirmation_required: "Confirm account deletion first.",
  };

  var root = document.getElementById("account-root");
  if (!root) return;

  var apiBase = (root.getAttribute("data-api-base") || "").replace(/\/+$/, "");
  var body = root.querySelector(".acct-body");
  if (!apiBase || !body) return;

  var state = { user: null, reviews: [], confirmDelete: false };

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
    if (h.indexOf("#sc_auth=") !== 0) return;
    var params = new URLSearchParams(h.slice(1));
    var token = params.get("sc_auth");
    if (token) setStoredToken(token);
    if (window.history && window.history.replaceState) {
      window.history.replaceState(
        null,
        "",
        window.location.pathname + window.location.search,
      );
    }
  }

  consumeAuthHash();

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
    if (error instanceof TypeError) return "Couldn't reach the account server. Try again later.";
    return "Something went wrong. Try again.";
  }

  function signInUrl() {
    return apiBase + "/auth/google?return_to=" + encodeURIComponent(window.location.href);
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

  function formatGameTitle(slug) {
    return String(slug || "")
      .split("-")
      .filter(Boolean)
      .map(function (part) {
        return part.charAt(0).toUpperCase() + part.slice(1);
      })
      .join(" ");
  }

  function scoreClass(score) {
    if (score >= 75) return "high";
    if (score >= 50) return "mid";
    return "low";
  }

  function scoreBadge(score) {
    var n = Math.round(Number(score));
    var badge = el("span", "ur-score " + scoreClass(n), isFinite(n) ? String(n) : "—");
    badge.setAttribute("aria-label", "Score " + n + " out of 100");
    return badge;
  }

  function avatarNode(user) {
    if (user && user.avatar_url && /^https?:\/\//i.test(user.avatar_url)) {
      var img = document.createElement("img");
      img.className = "acct-avatar";
      img.src = user.avatar_url;
      img.alt = "";
      img.width = 48;
      img.height = 48;
      img.referrerPolicy = "no-referrer";
      return img;
    }
    var initial = ((user && user.display_name) || "?").trim().charAt(0).toUpperCase() || "?";
    return el("span", "acct-avatar acct-avatar-fallback", initial);
  }

  function renderSignedOut(flash) {
    var frag = document.createDocumentFragment();
    if (flash) {
      var note = el("p", "ur-flash", flash);
      note.setAttribute("role", "status");
      frag.appendChild(note);
    }
    var card = el("section", "acct-card");
    card.appendChild(el("h2", "acct-heading", "Sign in to your account"));
    card.appendChild(
      el(
        "p",
        "acct-copy",
        "With a SourceCritic account you can write and edit user reviews on game pages, join review comments, and manage your display name and profile.",
      ),
    );
    var actions = el("div", "acct-actions");
    var signIn = el("a", "ur-btn", "Sign in with Google");
    signIn.href = signInUrl();
    actions.appendChild(signIn);
    card.appendChild(actions);
    frag.appendChild(card);
    body.replaceChildren(frag);
    root.setAttribute("data-state", "signed-out");
  }

  function profileSection(user) {
    var section = el("section", "acct-card");
    var header = el("div", "acct-profile-head");
    header.appendChild(avatarNode(user));
    var meta = el("div", "acct-profile-meta");
    meta.appendChild(el("h2", "acct-heading", user.display_name));
    if (user.created_at) {
      meta.appendChild(el("p", "acct-muted", "Member since " + formatDate(user.created_at)));
    }
    header.appendChild(meta);

    var signOut = el("button", "ur-btn ur-btn-quiet", "Sign out");
    signOut.type = "button";
    signOut.addEventListener("click", function () {
      signOut.disabled = true;
      api("/auth/logout", { method: "POST" })
        .catch(function () {})
        .then(function () {
          clearStoredToken();
          state.user = null;
          state.reviews = [];
          state.confirmDelete = false;
          renderSignedOut("Signed out.");
        });
    });
    header.appendChild(signOut);
    section.appendChild(header);

    var form = el("form", "acct-form");
    form.noValidate = true;
    var label = el("label", "ur-field");
    label.appendChild(el("span", "", "Display name"));
    var input = document.createElement("input");
    input.type = "text";
    input.minLength = NAME_MIN;
    input.maxLength = NAME_MAX;
    input.required = true;
    input.value = user.display_name || "";
    label.appendChild(input);
    form.appendChild(label);

    var status = el("p", "ur-status", "");
    status.setAttribute("role", "status");
    form.appendChild(status);

    var actions = el("div", "acct-actions");
    var save = el("button", "ur-btn", "Save display name");
    save.type = "submit";
    actions.appendChild(save);
    form.appendChild(actions);

    form.addEventListener("submit", function (event) {
      event.preventDefault();
      var trimmed = input.value.trim();
      if (trimmed.length < NAME_MIN) {
        status.textContent = ERRORS.display_name_too_short;
        return;
      }
      if (trimmed.length > NAME_MAX) {
        status.textContent = ERRORS.display_name_too_long;
        return;
      }
      save.disabled = true;
      status.textContent = "Saving…";
      api("/account/me", {
        method: "PATCH",
        json: { display_name: trimmed },
      })
        .then(function (payload) {
          if (payload && payload.user) {
            state.user = payload.user;
          } else {
            state.user.display_name = trimmed;
          }
          renderSignedIn("Display name updated.");
        })
        .catch(function (error) {
          save.disabled = false;
          status.textContent = errorText(error);
        });
    });

    section.appendChild(form);
    return section;
  }

  function reviewCard(review) {
    var card = el("article", "ur-card acct-review");
    var head = el("div", "ur-card-head");

    var info = el("div", "acct-review-info");
    var titleLine = el("span", "ur-name-line");
    var gameLink = el("a", "acct-game-link", formatGameTitle(review.game_slug));
    gameLink.href = "/game/" + encodeURIComponent(review.game_slug) + "/#user-reviews";
    titleLine.appendChild(gameLink);
    if (review.platform) {
      titleLine.appendChild(el("span", "ur-port-tag", review.platform));
    }
    info.appendChild(titleLine);

    var dateLine = el("span", "ur-date-line");
    var date = el("time", "ur-date", formatDate(review.created_at));
    if (review.created_at) date.dateTime = review.created_at.replace(" ", "T") + "Z";
    dateLine.appendChild(date);
    if (review.updated_at && review.created_at && review.updated_at !== review.created_at) {
      dateLine.appendChild(el("span", "ur-edited", "(edited)"));
    }
    info.appendChild(dateLine);
    head.appendChild(info);
    head.appendChild(scoreBadge(review.score));
    card.appendChild(head);

    if (review.status === "hidden") {
      card.appendChild(el("p", "ur-note", "Hidden by a moderator."));
    }

    card.appendChild(el("p", "ur-text", review.body));

    var meta = el(
      "p",
      "acct-review-counts",
      (review.votes_count || 0) +
        " helpful · " +
        (review.comments_count || 0) +
        " comments",
    );
    card.appendChild(meta);

    var actions = el("div", "ur-actions");
    var editLink = el("a", "ur-btn ur-btn-quiet", "Edit on game page");
    editLink.href = "/game/" + encodeURIComponent(review.game_slug) + "/#user-reviews";
    actions.appendChild(editLink);

    var del = el("button", "ur-btn ur-btn-quiet ur-btn-danger", "Delete");
    del.type = "button";
    del.addEventListener("click", function () {
      if (!window.confirm("Delete this review? This cannot be undone.")) return;
      del.disabled = true;
      api("/reviews/" + encodeURIComponent(review.id), { method: "DELETE" })
        .then(function () {
          state.reviews = state.reviews.filter(function (item) {
            return item.id !== review.id;
          });
          renderSignedIn("Review deleted.");
        })
        .catch(function (error) {
          del.disabled = false;
          window.alert(errorText(error));
        });
    });
    actions.appendChild(del);
    card.appendChild(actions);

    return card;
  }

  function reviewsSection(reviews) {
    var section = el("section", "acct-section");
    section.appendChild(el("h2", "acct-heading", "Your reviews (" + reviews.length + ")"));
    if (!reviews.length) {
      section.appendChild(
        el("p", "acct-muted", "You haven't written any user reviews yet."),
      );
      return section;
    }
    var list = el("div", "ur-list");
    reviews.forEach(function (review) {
      list.appendChild(reviewCard(review));
    });
    section.appendChild(list);
    return section;
  }

  function dangerSection() {
    var section = el("section", "acct-card acct-danger");
    section.appendChild(el("h2", "acct-heading", "Delete account"));
    section.appendChild(
      el(
        "p",
        "acct-copy",
        "Permanently delete your account, along with all of your user reviews, comments, and votes. This cannot be undone.",
      ),
    );
    var status = el("p", "ur-status", "");
    status.setAttribute("role", "status");

    var actions = el("div", "acct-actions");
    if (!state.confirmDelete) {
      var start = el("button", "ur-btn ur-btn-quiet ur-btn-danger", "Delete account");
      start.type = "button";
      start.addEventListener("click", function () {
        state.confirmDelete = true;
        renderSignedIn();
      });
      actions.appendChild(start);
    } else {
      var confirmBtn = el(
        "button",
        "ur-btn ur-btn-danger-solid",
        "Yes, permanently delete my account",
      );
      confirmBtn.type = "button";
      confirmBtn.addEventListener("click", function () {
        confirmBtn.disabled = true;
        status.textContent = "Deleting account…";
        api("/account/me", {
          method: "DELETE",
          headers: { "X-Confirm": "true" },
          json: { confirm: true },
        })
          .then(function () {
            clearStoredToken();
            state.user = null;
            state.reviews = [];
            state.confirmDelete = false;
            renderSignedOut("Your account has been deleted.");
          })
          .catch(function (error) {
            confirmBtn.disabled = false;
            status.textContent = errorText(error);
          });
      });

      var cancelBtn = el("button", "ur-btn ur-btn-quiet", "Cancel");
      cancelBtn.type = "button";
      cancelBtn.addEventListener("click", function () {
        state.confirmDelete = false;
        renderSignedIn();
      });
      actions.appendChild(confirmBtn);
      actions.appendChild(cancelBtn);
    }

    section.appendChild(actions);
    section.appendChild(status);
    return section;
  }

  function renderSignedIn(flash) {
    var frag = document.createDocumentFragment();
    if (flash) {
      var note = el("p", "ur-flash", flash);
      note.setAttribute("role", "status");
      frag.appendChild(note);
    }
    frag.appendChild(profileSection(state.user));
    frag.appendChild(reviewsSection(state.reviews));
    frag.appendChild(dangerSection());
    body.replaceChildren(frag);
    root.setAttribute("data-state", "signed-in");
  }

  function load() {
    api("/account/me")
      .then(function (payload) {
        state.user = payload && payload.user ? payload.user : null;
        state.reviews = Array.isArray(payload && payload.reviews) ? payload.reviews : [];
        if (!state.user) {
          renderSignedOut();
        } else {
          renderSignedIn();
        }
      })
      .catch(function (error) {
        if (error && error.status === 401) {
          renderSignedOut();
          return;
        }
        body.replaceChildren(el("p", "ur-muted", errorText(error)));
        root.setAttribute("data-state", "error");
      });
  }

  load();
})();
