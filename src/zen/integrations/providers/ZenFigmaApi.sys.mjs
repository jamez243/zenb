// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

import { zenRust } from "resource:///modules/ZenRust.sys.mjs";

/**
 * @param {object} json
 * @returns {{id: string, title: string, icon: null, time: number}[] | null}
 *   The files most recently touched first, or null when this is not that
 *   answer.
 */
export function parseRecentFiles(json) {
  return zenRust("figmaParseRecentFiles", { json: json ?? null });
}
