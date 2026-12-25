/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

import { zenRust } from "resource:///modules/ZenRust.sys.mjs";

const lazy = {};

ChromeUtils.defineESModuleGetters(lazy, {
  JSONFile: "resource://gre/modules/JSONFile.sys.mjs",
});

const LEGACY_PREF = "zen.urlbar.suggestions-learner";

export class ZenUrlbarResultsLearner {
  #path;
  #file = null;
  #loading = null;

  /**
   * @param {string} path
   */
  constructor(path) {
    this.#path = path;
  }

  load() {
    this.#loading ??= this.#load();
    return this.#loading;
  }

  async #load() {
    const file = new lazy.JSONFile({ path: this.#path });
    await file.load();
    file.data.picks ??= {};
    this.#file = file;
    this.#migrateLegacyPref();
  }

  #migrateLegacyPref() {
    if (!Services.prefs.prefHasUserValue(LEGACY_PREF)) {
      return;
    }
    try {
      const legacy = JSON.parse(Services.prefs.getStringPref(LEGACY_PREF));
      const now = Date.now();
      for (const [commandId, score] of Object.entries(legacy)) {
        if (typeof score == "number" && score > 0) {
          (this.#file.data.picks[commandId] ??= {})[""] ??= [score, now];
        }
      }
    } catch {}
    Services.prefs.clearUserPref(LEGACY_PREF);
    this.#file.saveSoon();
  }

  /**
   * @param {string} commandId
   * @param {string} input What was typed when the command was picked.
   * @param {number} [now]
   */
  record(commandId, input, now = Date.now()) {
    if (!this.#file || !commandId) {
      return;
    }
    this.#file.data.picks[commandId] = zenRust("learnerRecord", {
      inputs: this.#file.data.picks[commandId] ?? {},
      input,
      now,
    });
    this.#file.saveSoon();
  }

  /**
   * @param {string} commandId
   * @param {string} query The trimmed, lower case search string.
   * @param {number} [now]
   * @returns {{ score: number, habitual: boolean }}
   */
  rank(commandId, query, now = Date.now()) {
    return zenRust("learnerRank", {
      inputs: this.#file?.data.picks[commandId] ?? {},
      query,
      now,
    });
  }

  async finalize() {
    await this.#file?.finalize();
  }
}

export const zenUrlbarResultsLearner = new ZenUrlbarResultsLearner(
  PathUtils.join(PathUtils.profileDir, "zen-urlbar-commands.json")
);
