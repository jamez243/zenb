/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

import {
  UrlbarProvider,
  UrlbarUtils,
} from "moz-src:///browser/components/urlbar/UrlbarUtils.sys.mjs";
import { UrlbarShared } from "chrome://browser/content/urlbar/UrlbarShared.mjs";
import { formatValueSync } from "resource:///modules/ZenUBGlobalActions.sys.mjs";
import { zenRust } from "resource:///modules/ZenRust.sys.mjs";

const lazy = {};

ChromeUtils.defineESModuleGetters(lazy, {
  UrlbarResult: "chrome://browser/content/urlbar/UrlbarResult.mjs",
  BrowserWindowTracker: "resource:///modules/BrowserWindowTracker.sys.mjs",
  UrlbarPrefs: "moz-src:///browser/components/urlbar/UrlbarPrefs.sys.mjs",
  UrlbarProviderOpenTabs:
    "moz-src:///browser/components/urlbar/UrlbarProviderOpenTabs.sys.mjs",
  ZenSessionStore: "resource:///modules/zen/ZenSessionManager.sys.mjs",
});

const DYNAMIC_TYPE_NAME = "zen-folders";

export class ZenUrlbarProviderSidebar extends UrlbarProvider {
  get name() {
    return "ZenUrlbarProviderSidebar";
  }

  /**
   * @returns {Values<typeof UrlbarShared.PROVIDER_TYPE>}
   */
  get type() {
    return UrlbarShared.PROVIDER_TYPE.PROFILE;
  }

  async isActive(queryContext) {
    return (
      !queryContext.isPrivate &&
      !!queryContext.tokens.length &&
      queryContext.sources.includes(UrlbarShared.RESULT_SOURCE.TABS) &&
      lazy.UrlbarPrefs.get("suggest.openpage")
    );
  }

  async startQuery(queryContext, addCallback) {
    const sidebar = lazy.ZenSessionStore.getSidebarData();
    if (!sidebar) {
      return;
    }
    const tokens = queryContext.tokens.map(t => t.lowerCaseValue);
    this.#addFolders(sidebar, tokens, queryContext, addCallback);
    this.#addTabs(sidebar, tokens, queryContext, addCallback);
  }

  #addTabs(sidebar, tokens, queryContext, addCallback) {
    const openTabUrls = lazy.UrlbarProviderOpenTabs.getOpenTabUrls();
    const openTabsByUrl = {};
    for (const [url, entries] of openTabUrls) {
      openTabsByUrl[url] = [...entries].map(([contextId, tabGroup]) => ({
        userContextId: Number(contextId) || 0,
        tabGroup: tabGroup ?? null,
      }));
    }
    const activeSpace =
      lazy.BrowserWindowTracker.getTopWindow().gZenWorkspaces.activeWorkspace;
    const matches = zenRust("sidebarMatchTabs", {
      tabs: (sidebar.tabs || []).map(tabData => ({
        zenEssential: !!tabData.zenEssential,
        zenWorkspace:
          typeof tabData.zenWorkspace === "string"
            ? tabData.zenWorkspace
            : null,
        zenStaticLabel:
          typeof tabData.zenStaticLabel === "string"
            ? tabData.zenStaticLabel
            : null,
        index: typeof tabData.index === "number" ? tabData.index : null,
        userContextId: Number(tabData.userContextId) || 0,
        entries: (tabData.entries || []).map(entry => ({
          url: typeof entry?.url === "string" ? entry.url : null,
          title: typeof entry?.title === "string" ? entry.title : null,
        })),
      })),
      openTabsByUrl,
      activeSpace: typeof activeSpace === "string" ? activeSpace : null,
      currentPage:
        typeof queryContext.currentPage === "string"
          ? queryContext.currentPage
          : null,
      tokens,
      maxResults: Math.max(0, queryContext.maxResults || 0),
    });
    for (const match of matches) {
      addCallback(
        this,
        new lazy.UrlbarResult({
          type: UrlbarShared.RESULT_TYPE.TAB_SWITCH,
          source: UrlbarShared.RESULT_SOURCE.TABS,
          payload: {
            url: match.url,
            title: match.title,
            icon: UrlbarShared.getIconForUrl(match.url),
            userContext: UrlbarUtils.getUserContextData(match.userContextId),
            tabGroup: match.tabGroup ?? undefined,
            action: lazy.UrlbarPrefs.get("secondaryActions.switchToTab")
              ? UrlbarUtils.createTabSwitchSecondaryAction(match.userContextId)
              : undefined,
          },
          highlights: {
            url: UrlbarShared.HIGHLIGHT.TYPED,
            title: UrlbarShared.HIGHLIGHT.TYPED,
          },
        })
      );
    }
  }

  #addFolders(sidebar, tokens, queryContext, addCallback) {
    const matches = zenRust("sidebarMatchFolders", {
      folders: (sidebar.folders || []).map(folder => ({
        id: String(folder.id),
        name: typeof folder.name === "string" ? folder.name : null,
        parentId: typeof folder.parentId === "string" ? folder.parentId : null,
        workspaceId:
          typeof folder.workspaceId === "string" ? folder.workspaceId : null,
        userIcon: typeof folder.userIcon === "string" ? folder.userIcon : null,
        splitViewGroup: !!folder.splitViewGroup,
      })),
      spaces: (sidebar.spaces || []).map(space => ({
        uuid: String(space.uuid),
        name: typeof space.name === "string" ? space.name : null,
      })),
      tokens,
      maxResults: queryContext.maxResults || 0,
    });
    for (const match of matches) {
      addCallback(
        this,
        new lazy.UrlbarResult({
          type: UrlbarShared.RESULT_TYPE.DYNAMIC,
          source: UrlbarShared.RESULT_SOURCE.TABS,
          payload: {
            dynamicType: DYNAMIC_TYPE_NAME,
            zenFolderId: match.id,
            titleL10n: "zen-action-open",
            userIcon: match.userIcon ?? undefined,
            icon: "chrome://browser/skin/zen-icons/folder.svg",
            path: match.path,
          },
          suggestedIndex: match.suggestedIndex,
        })
      );
    }
  }

  getViewUpdate(result) {
    return {
      icon: { attributes: { src: result.payload.icon } },
      titleStrong: {
        textContent: formatValueSync(result.payload.titleL10n),
        attributes: { dir: "ltr" },
      },
      path: {
        textContent: result.payload.path,
        attributes: { dir: "ltr", hidden: !result.payload.path },
      },
      userIcon: {
        attributes: {
          src: result.payload.userIcon,
          hidden: !result.payload.userIcon,
        },
      },
    };
  }

  getViewTemplate() {
    return {
      attributes: {
        selectable: true,
      },
      children: [
        {
          name: "icon",
          tag: "img",
          classList: ["urlbarView-favicon", "urlbarView-action-favicon"],
        },
        {
          name: "title",
          tag: "span",
          classList: ["urlbarView-title"],
          children: [
            {
              name: "titleStrong",
              tag: "strong",
            },
          ],
        },
        {
          tag: "span",
          classList: ["urlbarView-prettyName"],
          children: [
            {
              name: "userIcon",
              tag: "img",
              attributes: { hidden: true },
            },
            {
              name: "path",
              tag: "span",
            },
          ],
        },
      ],
    };
  }

  onEngagement(queryContext, controller, details) {
    const { zenFolderId } = details.result.payload;
    if (!zenFolderId) {
      return;
    }
    const ownerGlobal = details.element.documentGlobal;
    ownerGlobal.gBrowser.selectedBrowser.focus();
    const folder = ownerGlobal.document.getElementById(zenFolderId);
    if (folder?.isZenFolder) {
      ownerGlobal.gZenFolders.revealFolder(folder);
    }
  }
}
