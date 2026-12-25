// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

import { zenRust } from "resource:///modules/ZenRust.sys.mjs";

/**
 * @param {nsIURI} uri
 * @returns {{repo: string, number: number} | null} The pull request a GitHub
 *   page is about, or null for any other page.
 */
export function parsePullUrl(uri) {
  return zenRust("githubParsePullUrl", { filePath: uri?.filePath ?? "" });
}

/**
 * A bot's login carries a [bot] suffix that neither its name nor its avatar
 * path is under.
 *
 * @param {string} [login]
 * @returns {string}
 */
export function authorName(login) {
  return zenRust("githubAuthorName", { login });
}

/**
 * What the panel shows for a pull request, from its dashboard result.
 *
 * @param {object} pr
 * @returns {object}
 */
export function pullItem(pr) {
  return zenRust("githubPullItem", { pr });
}
