/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

import { zenRust } from "resource:///modules/ZenRust.sys.mjs";
import { AppConstants } from "resource://gre/modules/AppConstants.sys.mjs";
import { XPCOMUtils } from "resource://gre/modules/XPCOMUtils.sys.mjs";

const lazy = {};

ChromeUtils.defineESModuleGetters(lazy, {
  ContextualIdentityService:
    "moz-src:///toolkit/components/contextualidentity/ContextualIdentityService.sys.mjs",
  PlacesUtils: "resource://gre/modules/PlacesUtils.sys.mjs",
});

XPCOMUtils.defineLazyPreferenceGetter(
  lazy,
  "gBookmarksAsPinnedFolders",
  "zen.migration.bookmarks-as-pinned-folders",
  true
);

XPCOMUtils.defineLazyPreferenceGetter(
  lazy,
  "gMaxPinnedTabsPerRoot",
  "zen.migration.bookmarks-as-pinned-folders.max-tabs",
  250
);

XPCOMUtils.defineLazyPreferenceGetter(
  lazy,
  "gMaxSubfolders",
  "zen.folders.max-subfolders",
  5
);

const kArcDefaultProfile = "Default";
const kContainerColors = [
  "blue",
  "turquoise",
  "green",
  "yellow",
  "orange",
  "red",
  "pink",
  "purple",
];

/**
 * @param {{colors: number[][], intensity: number|null, noise: number|null, overlay: string|null}} arcTheme
 *   The colors (first one primary) and modifiers read from Arc.
 * @returns {object} A Zen space theme, as nsZenThemePicker.getTheme builds it
 */
function spaceThemeFromArc(arcTheme) {
  return zenRust("migrationSpaceThemeFromArc", {
    theme: arcTheme,
    isMacos: AppConstants.platform === "macosx",
  });
}

/**
 * Helpers shared by the browser migrators to turn other browsers' sidebars
 * and bookmark trees into Zen spaces, folders, pinned tabs and essentials.
 */
class ZenMigrationUtilsClass {
  /**
   * Number of spaces created by the last Arc import, shown by the wizard.
   *
   * @type {number}
   */
  lastImportedSpaceCount = 0;

  get browserWindow() {
    const candidates = [Services.wm.getMostRecentBrowserWindow()];
    for (const win of Services.wm.getEnumerator("navigator:browser")) {
      candidates.push(win);
    }
    return (
      candidates.find(
        win =>
          win &&
          !win.closed &&
          win.gZenWorkspaces?.workspaceEnabled &&
          !win.gZenWorkspaces.privateWindowOrDisabled
      ) ?? null
    );
  }

  /**
   * Converts Arc's StorableSidebar.json into an import plan. `containers` is
   * a key/value list: the `global` entry is the main sidebar, and each
   * `littleBrowser` entry is the sidebar of a Little Arc window, which only
   * holds an untitled space with unpinned tabs and is skipped.
   *
   * @param {object} sidebar The parsed JSON file.
   * @returns {{favorites: object[], spaces: object[]}}
   *   `favorites` holds Arc's top apps (Zen essentials) and each space its
   *   title, optional emoji icon, theme colors and pinned items tree. Tabs
   *   renamed in Arc are flagged with `renamed`.
   */
  parseArcSidebar(sidebar) {
    return zenRust("migrationParseArcSidebar", {
      sidebar: sidebar ?? null,
    });
  }

  /**
   * The part of an import plan that belongs to one Arc profile.
   *
   * @param {{favorites: object[], spaces: object[]}} plan
   * @param {string} [profileId] A Chromium profile directory name. Without
   *   one the whole plan is returned.
   */
  filterArcPlan(plan, profileId) {
    if (!profileId) {
      return plan;
    }
    return zenRust("migrationFilterArcPlan", {
      plan,
      profileId,
    });
  }

  /**
   * The container that stands in for an Arc profile.
   *
   * @param {{id: string, name: string}|null} profile
   * @returns {number} The userContextId, 0 for no container.
   */
  containerIdForArcProfile(profile) {
    if (!profile || profile.id === kArcDefaultProfile) {
      return 0;
    }
    const name = (profile.name || profile.id).trim() || profile.id;
    const identities = lazy.ContextualIdentityService.getPublicIdentities();
    const existing = identities.find(
      identity =>
        lazy.ContextualIdentityService.getUserContextLabel(
          identity.userContextId
        ) === name
    );
    if (existing) {
      return existing.userContextId;
    }
    const color = kContainerColors[identities.length % kContainerColors.length];
    return lazy.ContextualIdentityService.create(name, "fingerprint", color)
      .userContextId;
  }

  /**
   * Creates the spaces, pinned tabs, folders and essentials of a plan.
   *
   * @param {{favorites: object[], spaces: object[]}} plan
   * @param {Window} [win]
   * @param {object} [options]
   * @param {number} [options.containerTabId] The container the new spaces and
   *   their tabs belong to, 0 for none.
   * @returns {Promise<number>} How many spaces were imported.
   */
  async applyArcSidebar(
    plan,
    win = this.browserWindow,
    { containerTabId = 0 } = {}
  ) {
    if (!win) {
      throw new Error("ZenMigrationUtils: no window to import spaces into");
    }
    const { gZenWorkspaces, gZenPinnedTabManager } = win;
    await gZenWorkspaces.promiseInitialized;

    const leftovers = [];
    for (const favorite of plan.favorites) {
      const tab = this.#createLazyTab(win, favorite, containerTabId);
      if (
        !gZenPinnedTabManager.canEssentialBeAdded(tab) ||
        !gZenPinnedTabManager.addToEssentials(tab)
      ) {
        leftovers.push(tab);
      }
    }

    let count = 0;
    for (const space of plan.spaces) {
      const uuid = await this.#ensureSpace(
        win,
        space,
        count === 0 && !containerTabId,
        containerTabId
      );
      if (count === 0) {
        for (const tab of leftovers.splice(0)) {
          this.#pinTabInto(win, tab, uuid, null);
        }
      }
      this.#applyItems(win, space.items, uuid, null, 0, { containerTabId });
      count++;
    }
    for (const tab of leftovers.splice(0)) {
      this.#pinTabInto(win, tab, gZenWorkspaces.activeWorkspace, null);
    }

    this.lastImportedSpaceCount = count;
    return count;
  }

  /**
   * Called by MigrationUtils once a bookmarks tree has been inserted.
   *
   * @param {object[]} bookmarks The tree given to insertTree.
   * @returns {Promise<void>}
   */
  async onBookmarksImported(bookmarks) {
    if (!lazy.gBookmarksAsPinnedFolders) {
      return;
    }
    const items = this.bookmarkTreeToItems(bookmarks);
    if (!items.length) {
      return;
    }
    const win = this.browserWindow;
    if (!win) {
      return;
    }
    try {
      await this.importItems(items, win);
    } catch (ex) {
      console.error("ZenMigrationUtils: failed to pin bookmark folders", ex);
    }
  }

  /**
   * Keeps only the folders of a bookmarks tree, as an import plan. Loose
   * bookmarks stay bookmarks.
   *
   * @param {object[]} children A `PlacesUtils.bookmarks.insertTree` tree.
   * @returns {object[]}
   */
  bookmarkTreeToItems(children) {
    if (!Array.isArray(children)) {
      return [];
    }
    return zenRust("migrationBookmarkTreeToItems", {
      children,
      typeFolder: lazy.PlacesUtils.bookmarks.TYPE_FOLDER,
      typeBookmark: lazy.PlacesUtils.bookmarks.TYPE_BOOKMARK,
    });
  }

  /**
   * Creates the pinned tabs and folders of a plan inside a space.
   *
   * @param {object[]} items
   * @param {Window} [win]
   * @param {object} [options]
   * @param {string} [options.workspaceId] Defaults to the active space.
   * @param {number} [options.maxTabs] Pinned tab budget, 0 for unlimited.
   */
  async importItems(
    items,
    win = this.browserWindow,
    { workspaceId, maxTabs = lazy.gMaxPinnedTabsPerRoot } = {}
  ) {
    if (!win) {
      throw new Error("ZenMigrationUtils: no window to import items into");
    }
    await win.gZenWorkspaces.promiseInitialized;
    const uuid = workspaceId ?? win.gZenWorkspaces.activeWorkspace;
    const budget = maxTabs > 0 ? { remaining: maxTabs } : null;
    this.#applyItems(win, items, uuid, null, 0, { budget });
  }

  // Finds or creates the Zen space an Arc space maps to and resolves to its
  // uuid. A fresh profile's untouched active space is reused for the first
  // import instead of being left behind empty.
  async #ensureSpace(win, space, canReuseActive, containerTabId = 0) {
    const { gZenWorkspaces, gBrowser } = win;
    if (canReuseActive) {
      const active = gZenWorkspaces.getActiveWorkspaceFromCache();
      const element = gZenWorkspaces.activeWorkspaceElement;
      const hasPins =
        !element ||
        [...element.pinnedTabsContainer.children].some(
          child =>
            (gBrowser.isTab(child) && !child.hasAttribute("zen-empty-tab")) ||
            gBrowser.isTabGroup(child)
        );
      if (active && !hasPins) {
        active.name = space.title;
        if (space.icon) {
          active.icon = space.icon;
        }
        if (space.theme?.colors.length) {
          active.theme = spaceThemeFromArc(space.theme);
        }
        gZenWorkspaces.saveWorkspace(active);
        gZenWorkspaces.updateWorkspaceIndicator(active, element.indicator);
        if (space.theme?.colors.length) {
          win.gZenThemePicker?.onWorkspaceChange(active);
        }
        return active.uuid;
      }
    }
    const data = await gZenWorkspaces.createAndSaveWorkspace(
      space.title,
      space.icon,
      /* dontChange */ true,
      containerTabId
    );
    if (!data) {
      throw new Error("ZenMigrationUtils: spaces are disabled in this window");
    }
    if (space.theme?.colors.length) {
      data.theme = spaceThemeFromArc(space.theme);
      gZenWorkspaces.saveWorkspace(data);
      win.gZenThemePicker?.invalidateGradientCache(data.uuid);
    }
    if (!gZenWorkspaces.workspaceElement(data.uuid)) {
      await gZenWorkspaces.propagateWorkspaces(gZenWorkspaces.getWorkspaces());
    }
    return data.uuid;
  }

  // Walks a plan, creating pinned tabs and folders in order. Folders deeper
  // than Zen allows are flattened into their parent. `context.budget` is an
  // optional `{ remaining }` counter decremented per pinned tab and
  // `context.containerTabId` the container the tabs open in.
  #applyItems(win, items, workspaceId, parentFolder, depth, context) {
    const { budget, containerTabId = 0 } = context;
    for (const item of items) {
      if (budget && budget.remaining <= 0) {
        return;
      }
      if (item.type === "tab") {
        if (budget) {
          budget.remaining--;
        }
        const tab = this.#createLazyTab(win, item, containerTabId);
        this.#pinTabInto(win, tab, workspaceId, parentFolder);
      } else if (item.type === "folder") {
        if (depth >= lazy.gMaxSubfolders) {
          this.#applyItems(
            win,
            item.items,
            workspaceId,
            parentFolder,
            depth,
            context
          );
          continue;
        }
        const folder = win.gZenFolders.createFolder([], {
          label: item.title || "Folder",
          workspaceId,
          renameFolder: false,
          insertAfter: parentFolder?.groupContainer.lastElementChild,
        });
        this.#applyItems(
          win,
          item.items,
          workspaceId,
          folder,
          depth + 1,
          context
        );
        folder.collapsed = true;
      }
    }
  }

  // Opens an unloaded tab that already knows its pinned url and title, so it
  // shows up right away without loading anything.
  #createLazyTab(win, item, containerTabId = 0) {
    const tab = win.gBrowser.addTrustedTab(item.url, {
      userContextId: containerTabId || undefined,
      createLazyBrowser: true,
      inBackground: true,
      skipAnimation: true,
      skipBackgroundNotify: true,
      noInitialLabel: true,
      lazyTabTitle: item.title || undefined,
      skipRoute: true,
    });
    tab.setAttribute("zenDefaultUserContextId", "true");
    tab._zenPinnedInitialState = {
      entry: { url: item.url, title: item.title || "" },
    };
    if (item.renamed) {
      tab.zenStaticLabel = item.title;
    }
    return tab;
  }

  #pinTabInto(win, tab, workspaceId, parentFolder) {
    tab.setAttribute("zen-workspace-id", workspaceId);
    win.gBrowser.pinTab(tab);
    win.gZenWorkspaces.moveTabsToWorkspace([tab], workspaceId, {
      append: true,
    });
    if (parentFolder) {
      parentFolder.addTabs([tab]);
    }
  }
}

export const ZenMigrationUtils = new ZenMigrationUtilsClass();
