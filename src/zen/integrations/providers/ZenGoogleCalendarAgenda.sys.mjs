// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

import { zenRust } from "resource:///modules/ZenRust.sys.mjs";

export function isWebUrl(url) {
  return typeof url === "string" && zenRust("calendarIsWebUrl", { url });
}

function collectLocalTime(part, localTimes) {
  if (typeof part?.dateTime === "string" && part.dateTime) {
    if (!/(?:[Zz]|[+-]\d{2}:?\d{2})$/.test(part.dateTime.trim())) {
      const ms = new Date(part.dateTime).getTime();
      if (Number.isFinite(ms)) {
        localTimes[part.dateTime] = ms;
      }
    }
    return;
  }
  if (typeof part?.date === "string" && part.date) {
    const key = `${part.date}T00:00:00`;
    const ms = new Date(key).getTime();
    if (Number.isFinite(ms)) {
      localTimes[key] = ms;
    }
  }
}

/**
 * Reads the events of a Google Calendar `events.list` API response. The API
 * gives real end times and conference links, which the agenda page does not.
 *
 * @param {object} payload - The parsed JSON of the events call.
 * @returns {object[]} Items sorted all-day first, then by start.
 */
export function parseEvents(payload) {
  const localTimes = {};
  for (const event of payload?.items || []) {
    collectLocalTime(event?.start, localTimes);
    collectLocalTime(event?.end, localTimes);
  }
  return zenRust("calendarParseEvents", {
    payload: payload ?? {},
    localTimes,
  });
}

/**
 * The signed-in account's address, read from the calendar app's own page
 *
 * @param {string} html
 * @returns {string} The address, or "" when none was found.
 */
export function findAccountEmail(html) {
  return zenRust("calendarFindAccountEmail", {
    html: typeof html === "string" ? html : "",
  });
}
