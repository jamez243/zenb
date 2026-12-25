/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

import { XPCOMUtils } from "resource://gre/modules/XPCOMUtils.sys.mjs";
import { UrlbarProvider } from "moz-src:///browser/components/urlbar/UrlbarUtils.sys.mjs";
import { UrlbarShared } from "chrome://browser/content/urlbar/UrlbarShared.mjs";
import { labelFor } from "resource:///modules/ZenUBGlobalActions.sys.mjs";
import {
  actionViewTemplate,
  actionViewUpdate,
  makeActionResult,
} from "resource:///modules/ZenUBActionsProvider.sys.mjs";
import { zenRust } from "resource:///modules/ZenRust.sys.mjs";

const lazy = {};

ChromeUtils.defineESModuleGetters(lazy, {
  BrowserWindowTracker: "resource:///modules/BrowserWindowTracker.sys.mjs",
  UrlUtils: "resource://gre/modules/UrlUtils.sys.mjs",
});

XPCOMUtils.defineLazyPreferenceGetter(
  lazy,
  "enabledPref",
  "zen.urlbar.suggestions.quick-actions",
  true
);

/**
 * A provider that matches the urlbar input to spaces to switch to and folders
 * to pin the selected tab into.
 */
export class ZenUrlbarProviderSpaces extends UrlbarProvider {
  get name() {
    return "ZenUrlbarProviderSpaces";
  }

  /**
   * @returns {Values<typeof UrlbarShared.PROVIDER_TYPE>}
   */
  get type() {
    return UrlbarShared.PROVIDER_TYPE.PROFILE;
  }

  /**
   * @param {UrlbarQueryContext} queryContext
   */
  async isActive(queryContext) {
    return (
      queryContext.searchMode?.source ==
        UrlbarShared.RESULT_SOURCE.WORKSPACES ||
      queryContext.searchMode?.source ==
        UrlbarShared.RESULT_SOURCE.ZEN_ACTIONS ||
      (lazy.enabledPref &&
        queryContext.searchString &&
        queryContext.searchString.length < UrlbarShared.MAX_TEXT_LENGTH &&
        queryContext.searchString.length > 2 &&
        !lazy.UrlUtils.REGEXP_LIKE_PROTOCOL.test(queryContext.searchString))
    );
  }

  /**
   * @param {UrlbarQueryContext} queryContext
   * @param {Function} addCallback
   * @param {UrlbarParentController} [controller]
   */
  async startQuery(queryContext, addCallback, controller) {
    const window =
      controller?.browserWindow ?? lazy.BrowserWindowTracker.getTopWindow();
    const query = queryContext.trimmedLowerCaseSearchString;
    const isSpaceSearch =
      queryContext.searchMode?.source == UrlbarShared.RESULT_SOURCE.WORKSPACES;
    const isPrefixed =
      isSpaceSearch ||
      queryContext.searchMode?.source == UrlbarShared.RESULT_SOURCE.ZEN_ACTIONS;
    if (!query && !isPrefixed) {
      return;
    }

    const entries = this.#spaceEntries(window);
    if (!isSpaceSearch) {
      entries.push(...this.#folderEntries(window));
    }
    const matches = zenRust("urlbarMatchSpacesAndFolders", {
      query,
      rawSearchString: queryContext.searchString,
      isSpaceSearch,
      isPrefixed,
      entries: entries.map((entry, index) => ({
        index,
        label: entry.label,
        searchText: entry.searchText ?? null,
        prettyName: entry.extraPayload.prettyName,
      })),
    });

    for (const match of matches) {
      addCallback(
        this,
        makeActionResult(window, entries[match.index], {
          query: match.resultQuery,
          source:
            match.sourceKind === "workspaces"
              ? UrlbarShared.RESULT_SOURCE.WORKSPACES
              : UrlbarShared.RESULT_SOURCE.ZEN_ACTIONS,
          suggestedIndex: match.suggestedIndex,
        })
      );
    }
  }

  #spaceEntries(window) {
    if (window.gZenWorkspaces.privateWindowOrDisabled) {
      return [];
    }
    const label = labelFor("zen-action-focus-on");
    const activeSpaceId = window.gZenWorkspaces.activeWorkspace;
    return (window.gZenWorkspaces.getWorkspaces() ?? [])
      .filter(space => space.uuid !== activeSpaceId)
      .map(space => ({
        label,
        icon: "chrome://browser/skin/zen-icons/forward.svg",
        extraPayload: {
          workspaceId: space.uuid,
          prettyName: space.name,
          prettyIcon: space.icon,
          accentColor: window.gZenWorkspaces
            .workspaceElement(space.uuid)
            ?.style.getPropertyValue("--zen-primary-color"),
        },
      }));
  }

  #folderEntries(window) {
    const folders =
      window.gZenFolders?.getPinTargetsForTab(window.gBrowser.selectedTab) ??
      [];
    const label = labelFor("zen-action-pin-to-folder");
    return folders.map(folder => {
      const prettyName = window.gZenFolders.getPinTargetLabel(folder);
      return {
        label,
        searchText: `${label} ${prettyName}`,
        icon: "chrome://browser/skin/zen-icons/folder.svg",
        extraPayload: {
          folderId: folder.id,
          prettyName,
          prettyIcon: folder.iconURL || undefined,
        },
      };
    });
  }

  getPriority() {
    return 0;
  }

  getViewUpdate(result) {
    return actionViewUpdate(result);
  }

  getViewTemplate() {
    return actionViewTemplate();
  }

  onEngagement(_queryContext, controller, details) {
    const { workspaceId, folderId } = details.result.payload;
    const window = controller.browserWindow;
    window.gBrowser.selectedBrowser.focus();
    if (workspaceId) {
      window.gZenWorkspaces.changeWorkspaceWithID(workspaceId);
      return;
    }
    const folder = window.gBrowser.getTabGroupById(folderId);
    if (folder) {
      window.gZenFolders.pinTabToFolder(window.gBrowser.selectedTab, folder);
    }
  }
}
