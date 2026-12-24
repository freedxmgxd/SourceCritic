"""Release-date guards shared by discovery, pickup, and the one-time repair (issue #10).

IGDB sometimes moves a game's first_release_date to a later 1.0 launch. A stored
day-precision release day that belongs to the same game (an early access date,
or a port date) must stay. Only the one-time repair lowers a stored date.
"""

from __future__ import annotations

import json


def _valid_day(value) -> str | None:
    text = str(value or "")[:10]
    return text if len(text) == 10 and text[4] == "-" and text[7] == "-" else None


def platform_release_days(platform_releases) -> set[str]:
    """Day-precision dates from a platform->date mapping (dict or its JSON text)."""
    if isinstance(platform_releases, str):
        try:
            platform_releases = json.loads(platform_releases)
        except (TypeError, ValueError):
            return set()
    if not isinstance(platform_releases, dict):
        return set()
    return {day for day in (_valid_day(value) for value in platform_releases.values()) if day}


def known_release_days(platform_releases, precise_days=()) -> set[str]:
    """Every day-precision release date this game is known to have."""
    days = platform_release_days(platform_releases)
    days.update(day for day in (_valid_day(value) for value in (precise_days or ())) if day)
    return days


def keeps_stored_release(stored, incoming, known_days: set[str]) -> bool:
    """True when a later incoming original date must not replace the stored release day.

    The stored day has to be a known day-precision release of this game. An
    earlier incoming date is not covered here: it may still correct a wrong port date.
    """
    stored_day = _valid_day(stored)
    incoming_day = _valid_day(incoming)
    if not stored_day or not incoming_day:
        return False
    return incoming_day > stored_day and stored_day in known_days


def earliest_port_day(platform_releases) -> str | None:
    days = platform_release_days(platform_releases)
    return min(days) if days else None


def repaired_release_day(stored, platform_releases, today: str | None = None) -> str | None:
    """The earliest platform date, for a stored released_on that IGDB moved later.

    Only applies when the stored day is itself one of the game's platform dates
    and has already passed (today). That is the 1.0-launch pattern from issue #10.
    Other stored days (not a platform date, or upcoming) are left alone.
    None means nothing to repair.
    """
    stored_day = _valid_day(stored)
    days = platform_release_days(platform_releases)
    earliest = min(days) if days else None
    if not (stored_day and earliest and stored_day > earliest):
        return None
    if stored_day not in days:
        return None
    if today and stored_day > _valid_day(today):
        return None
    return earliest
