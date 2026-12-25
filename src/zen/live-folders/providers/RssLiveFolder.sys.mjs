// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

import { nsZenLiveFolderProvider } from "resource:///modules/zen/ZenLiveFolder.sys.mjs";
import { zenRust } from "resource:///modules/ZenRust.sys.mjs";

const DUBLIN_CORE_NS = "http://purl.org/dc/elements/1.1/";

const lazy = {};
ChromeUtils.defineESModuleGetters(lazy, {
  PlacesUtils: "resource://gre/modules/PlacesUtils.sys.mjs",
});

ChromeUtils.defineLazyGetter(
  lazy,
  "l10n",
  () => new Localization(["browser/zen-live-folders.ftl"])
);

export class nsRssLiveFolderProvider extends nsZenLiveFolderProvider {
  static type = "rss";

  constructor({ id, state, manager }) {
    super({ id, state, manager });

    this.state.url = state.url;
    this.state.maxItems = state.maxItems ?? 10;
    this.state.timeRange = state.timeRange ?? 0;
  }

  async fetchItems() {
    try {
      const { text } = await this.fetch(this.state.url);

      const doc = new DOMParser().parseFromString(text, "text/xml");

      // An error page (or anything else that isn't a feed) is a failed fetch,
      // not an empty feed. Otherwise every tab in the folder gets closed.
      const root = doc.documentElement?.localName;
      if (!zenRust("rssValidRoot", { localName: root ?? null })) {
        return "zen-live-folder-failed-fetch";
      }

      const cutoffTime = Date.now() - this.state.timeRange;

      const isAtom = doc.querySelector("feed > entry") !== null;
      const selector = isAtom ? "entry" : "item";
      const elements = doc.querySelectorAll(selector);

      const candidates = Array.from(elements).map(item => {
        const title = item.querySelector("title")?.textContent || "";

        const linkNode = item.querySelector("link");
        const url =
          isAtom && linkNode
            ? linkNode.getAttribute("href")
            : linkNode?.textContent || "";

        const guid = item.querySelector(isAtom ? "id" : "guid")?.textContent;
        const id = guid || url;

        let dateStr = item.querySelector(
          isAtom ? "updated" : "pubDate"
        )?.textContent;
        if (!dateStr && root === "RDF") {
          dateStr = item.getElementsByTagNameNS(DUBLIN_CORE_NS, "date")[0]
            ?.textContent;
        }
        const date = dateStr ? new Date(dateStr) : null;

        return { title, url, id, date };
      });
      const survivingIndices = zenRust("rssFilterItems", {
        items: candidates.map(item => {
          const ms = item.date ? item.date.getTime() : NaN;
          return {
            url: item.url || "",
            hasDate: Boolean(item.date),
            dateMs: Number.isFinite(ms) ? ms : null,
          };
        }),
        timeRange: Number(this.state.timeRange) || 0,
        cutoffTime,
        maxItems: Math.max(0, Number(this.state.maxItems) || 0),
      });
      const items = survivingIndices.map(index => candidates[index]);
      for (let item of items) {
        if (item.url) {
          try {
            const url = Services.io.newURI(item.url);
            const favicon =
              await lazy.PlacesUtils.favicons.getFaviconForPage(url);
            item.icon =
              favicon?.dataURI.spec ||
              this.manager.window.gZenEmojiPicker.getSVGURL("logo-rss.svg");
          } catch {
            // Ignore errors related to fetching favicons for individual items
          }
        }
      }
      return items;
    } catch (error) {
      console.error("Error fetching or parsing RSS feed:", error);
      return "zen-live-folder-failed-fetch";
    }
  }

  get options() {
    return zenRust("rssOptions", {
      maxItems: Number(this.state.maxItems) || 0,
      timeRange: Number(this.state.timeRange) || 0,
    });
  }

  // static so it can be easily accessed by the manager without having to create the live folder first
  static async getMetadata(url, window) {
    try {
      const response = await fetch(url);
      if (!response.ok) {
        return {
          label: "",
          icon: window.gZenEmojiPicker.getSVGURL("logo-rss.svg"),
        };
      }

      const text = await response.text();
      const doc = new DOMParser().parseFromString(text, "text/xml");

      const isAtom = doc.querySelector("feed") !== null;
      const title = (
        isAtom
          ? doc.querySelector("feed > title")?.textContent
          : doc.querySelector("rss > channel > title, channel > title")
              ?.textContent
      )?.trim();

      const linkNode = isAtom
        ? doc.querySelector(
            "feed > link[rel='alternate'][href], feed > link[href]"
          )
        : doc.querySelector("rss > channel > link, channel > link");
      const feedLink =
        (isAtom
          ? linkNode?.getAttribute("href")
          : linkNode?.textContent
        )?.trim() || "";

      const faviconPageUrl = feedLink ? new URL(feedLink, url).href : url;
      let favicon = await lazy.PlacesUtils.favicons.getFaviconForPage(
        Services.io.newURI(faviconPageUrl)
      );

      return {
        label: title || "",
        icon:
          favicon?.dataURI.spec ||
          window.gZenEmojiPicker.getSVGURL("logo-rss.svg"),
      };
    } catch (e) {
      return {
        label: "",
        icon: window.gZenEmojiPicker.getSVGURL("logo-rss.svg"),
      };
    }
  }

  static async promptForFeedUrl(window, initialUrl = "") {
    const input = { value: initialUrl };
    const [prompt] = await lazy.l10n.formatValues([
      "zen-live-folder-rss-prompt-feed-url",
    ]);
    const promptOk = Services.prompt.prompt(window, prompt, null, input, null, {
      value: null,
    });

    if (!promptOk) {
      return null;
    }

    try {
      const raw = (input.value ?? "").trim();
      if (!zenRust("rssIsHttpUrl", { url: raw })) {
        throw new Error();
      }
      const parsed = new URL(raw);
      return parsed.href;
    } catch {
      window.gZenUIManager.showToast("zen-live-folder-rss-invalid-url-title", {
        descriptionId: "zen-live-folder-rss-invalid-url-description",
        timeout: 6000,
      });
    }

    return null;
  }

  async getMetadata() {
    return nsRssLiveFolderProvider.getMetadata(
      this.state.url,
      this.manager.window
    );
  }

  async onOptionTrigger(option) {
    super.onOptionTrigger(option);

    const key = option.getAttribute("option-key");
    const value = option.getAttribute("option-value");

    if (!this.options.some(x => x.key === key)) {
      return;
    }

    switch (key) {
      case "feedURL": {
        const url = await nsRssLiveFolderProvider.promptForFeedUrl(
          this.manager.window,
          this.state.url
        );
        if (url) {
          this.state.url = url;
          this.refresh();
        }
        break;
      }
      case "maxItems":
      case "timeRange": {
        const parsedValue = Number.parseInt(value);
        if (!Number.isNaN(parsedValue)) {
          this.state[key] = parsedValue;
          this.refresh();
        }
        break;
      }
    }

    this.requestSave();
  }

  serialize() {
    return {
      state: this.state,
    };
  }
}
