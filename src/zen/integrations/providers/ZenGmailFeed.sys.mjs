// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

import { zenRust } from "resource:///modules/ZenRust.sys.mjs";

/**
 * The conversation id in an entry's link.
 *
 * @param {string} href
 * @returns {string}
 */
export function messageIdOf(href) {
  return zenRust("gmailMessageId", {
    href: typeof href === "string" ? href : "",
  });
}

/**
 * @param {string} xml
 * @returns {{email: string | null, messages: object[]} | null} The account
 *   and its unread messages, newest first, or null when this is not a feed.
 */
export function parseInboxFeed(xml) {
  return zenRust("gmailParseInboxFeed", {
    xml: typeof xml === "string" ? xml : "",
  });
}
