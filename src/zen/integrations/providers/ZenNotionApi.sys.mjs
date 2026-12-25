// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

import { zenRust } from "resource:///modules/ZenRust.sys.mjs";

/**
 * The workspaces in a loadUserContent answer, in the order the sidebar
 * lists them.
 *
 * @param {object} json
 * @returns {{id: string, name: string}[]}
 */
export function workspacesOf(json) {
  return zenRust("notionWorkspacesOf", { json: json ?? null });
}

/**
 * The pages in a getRecentPageVisits answer, most recently visited first.
 *
 * @param {object} json
 * @returns {{id: string, title: string, icon: string, time: number}[]}
 */
export function parseRecentPages(json) {
  return zenRust("notionParseRecentPages", { json: json ?? null });
}
