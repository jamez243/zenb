/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

import { zenRust } from "resource:///modules/ZenRust.sys.mjs";

const lazy = {};

ChromeUtils.defineESModuleGetters(lazy, {
  AppConstants: "resource://gre/modules/AppConstants.sys.mjs",
  ZenSettings: "resource:///modules/zen/settings/ZenSettings.sys.mjs",
});

const kUnfilteredPanes = new Set(["shortcuts"]);
const kMissAttribute = "data-filter-miss";

export class ZenSettingsFilter {
  #input = document.getElementById("zen-settings-filter");
  #moreButton = document.getElementById("zen-settings-filter-more");

  constructor(settings) {
    this.settings = settings;
    this.#input.addEventListener("input", () => this.#onInput());
    this.#input.addEventListener("keydown", event => {
      if (event.key == "Escape" && this.#input.value) {
        event.preventDefault();
        this.#input.value = "";
        this.#onInput();
      }
    });
    this.#moreButton.addEventListener("click", () => {
      lazy.ZenSettings.searchFirefoxSettings(this.#input.value.trim());
      window.close();
    });
    window.addEventListener("keydown", event => {
      const accel =
        lazy.AppConstants.platform == "macosx" ? event.metaKey : event.ctrlKey;
      if (accel && !event.altKey && event.key.toLowerCase() == "f") {
        event.preventDefault();
        this.focus();
      }
    });
  }

  focus() {
    this.#input.focus();
    this.#input.select();
  }

  get isActive() {
    return document.documentElement.hasAttribute("data-filtering");
  }

  clear() {
    this.#input.value = "";
    document.documentElement.removeAttribute("data-filtering");
    for (const element of document.querySelectorAll(`[${kMissAttribute}]`)) {
      element.removeAttribute(kMissAttribute);
    }
    document.getElementById("zen-settings-filter-empty").hidden = true;
    this.#moreButton.hidden = true;
  }

  #onInput() {
    const rawQuery = this.#input.value;
    const result = this.#computeFilter(rawQuery);
    if (!result.words.length) {
      if (this.isActive) {
        this.settings.showPane(this.settings.currentPane);
      }
      return;
    }
    if (!this.isActive) {
      document.documentElement.setAttribute("data-filtering", "");
      this.#moreButton.hidden = false;
      for (const section of Object.values(this.settings.sections)) {
        for (const pane of this.#panes) {
          section.onPaneShown?.(pane.dataset.pane);
        }
      }
      document.l10n.setAttributes(
        document.getElementById("zen-settings-title"),
        "zen-settings-window-filter-results"
      );
      this.#applyFilter(this.#computeFilter(rawQuery));
      return;
    }
    this.#applyFilter(result);
  }

  get #panes() {
    return [...document.querySelectorAll(".zen-settings-pane")].filter(
      pane => !kUnfilteredPanes.has(pane.dataset.pane)
    );
  }

  #computeFilter(rawQuery) {
    const categoryEls = [
      ...document.querySelectorAll(".zen-settings-category[data-pane]"),
    ];
    const domEntries = categoryEls.map(category => {
      const name = category.dataset.pane;
      const pane = document.getElementById(`zen-settings-pane-${name}`);
      const label = category.textContent.trim();
      const groupSet = new Set(pane.querySelectorAll(".zen-settings-group"));
      const groups = [...groupSet].map(group => {
        const rows = [...group.querySelectorAll(".zen-settings-row")];
        const heading = group.querySelector("h2");
        return {
          element: group,
          rowElements: rows,
          input: {
            hiddenWithinPane: isHiddenWithin(group, pane),
            headingText: heading ? textOf(heading) : null,
            fullText: textOf(group),
            rows: rows.map(row => ({
              hiddenWithinGroup: isHiddenWithin(row, group),
              text: textOf(row),
            })),
          },
        };
      });
      const nonGroupChildren = [...pane.children].filter(
        child =>
          !groupSet.has(child) && !child.querySelector(".zen-settings-group")
      );
      return {
        category,
        pane,
        label,
        groups,
        nonGroupChildren,
        input: {
          name,
          label,
          hidden: !!category.hidden,
          groups: groups.map(g => g.input),
          nonGroupChildCount: nonGroupChildren.length,
        },
      };
    });
    const output = zenRust("settingsFilterPanes", {
      rawQuery,
      categories: domEntries.map(e => e.input),
    });
    return { ...output, domEntries };
  }

  #applyFilter(result) {
    result.domEntries.forEach((entry, index) => {
      const catRes = result.categories[index];
      const { category, pane, label, groups, nonGroupChildren } = entry;
      if (!category.hidden && !kUnfilteredPanes.has(entry.input.name)) {
        pane.dataset.filterTitle = label;
        groups.forEach((group, groupIndex) => {
          const groupRes = catRes.groups[groupIndex];
          group.element.toggleAttribute(kMissAttribute, groupRes.miss);
          group.rowElements.forEach((row, rowIndex) => {
            row.toggleAttribute(kMissAttribute, groupRes.rowMiss[rowIndex]);
          });
        });
        for (const child of nonGroupChildren) {
          child.toggleAttribute(kMissAttribute, catRes.nonGroupChildrenMiss);
        }
      }
      pane.hidden = catRes.paneHidden;
      category.toggleAttribute(kMissAttribute, catRes.categoryMiss);
    });
    document.getElementById("zen-settings-filter-empty").hidden =
      result.anyMatch;
    document.getElementById("zen-settings-panes").scrollTop = 0;
  }
}

function textOf(element) {
  const labels = [...element.querySelectorAll("[label]")].map(labelled =>
    labelled.getAttribute("label")
  );
  return [element.textContent, ...labels].join(" ").toLowerCase();
}

function isHiddenWithin(element, ancestor) {
  for (let node = element; node && node != ancestor; node = node.parentNode) {
    if (node.hidden) {
      return true;
    }
  }
  return false;
}
