/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

import { zenRust } from "resource:///modules/ZenRust.sys.mjs";

const lazy = {};

ChromeUtils.defineESModuleGetters(lazy, {
  SearchService: "moz-src:///toolkit/components/search/SearchService.sys.mjs",
});

/**
 * @typedef {object} ZenSite
 * @property {string} id - Stays the same when the dump is updated.
 * @property {string} name - Shown as is, in every language.
 * @property {string[]} domains - Hosts without a leading "www.".
 * @property {string[]} keywords - Typing one of them offers the search.
 * @property {string} searchUrl - Holds "{searchTerms}" where the query goes.
 * @property {string} color - "#rrggbb".
 */

/**
 * @typedef {object} ZenSearchEngineMatch
 * @property {string} engineName - An installed search engine.
 */

class nsZenSiteSearch {
  #enginesWatched = false;
  #engines = [];

  QueryInterface = ChromeUtils.generateQI([
    "nsIObserver",
    "nsISupportsWeakReference",
  ]);

  observe() {
    this.#refreshEngines();
  }

  #watchEngines() {
    if (this.#enginesWatched) {
      return;
    }
    this.#enginesWatched = true;
    Services.obs.addObserver(this, "browser-search-engine-modified", true);
    this.#refreshEngines();
  }

  async #refreshEngines() {
    const engines = [];
    for (const engine of await lazy.SearchService.getVisibleEngines()) {
      if (engine.hideOneOffButton) {
        continue;
      }
      engines.push({
        name: engine.name,
        aliases: engine.aliases ?? [],
        searchUrlDomain: engine.searchUrlDomain ?? "",
      });
    }
    this.#engines = engines;
  }

  /**
   * @param {string} id
   * @returns {?ZenSite}
   */
  getById(id) {
    return zenRust("siteSearchById", { id });
  }

  /**
   * Finds the site the URL bar is pointing at.
   *
   * @param {string} typed - What the user typed.
   * @param {string} value - What the URL bar shows.
   * @returns {?(ZenSite|ZenSearchEngineMatch)}
   */
  match(typed, value) {
    this.#watchEngines();
    return zenRust("siteSearchMatch", {
      typed,
      value,
      engines: this.#engines,
    });
  }

  /**
   * @param {ZenSite} site
   * @param {string} query
   * @returns {string} The results page for the query, or the site itself when
   *   there is no query.
   */
  urlFor(site, query) {
    return zenRust("siteSearchUrl", {
      searchUrl: site.searchUrl,
      query,
    });
  }
}

export const ZenSiteSearch = new nsZenSiteSearch();
