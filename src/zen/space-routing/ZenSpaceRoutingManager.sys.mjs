/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

import { JSONFile } from "resource://gre/modules/JSONFile.sys.mjs";
import { zenRust } from "resource:///modules/ZenRust.sys.mjs";

const lazy = {};

ChromeUtils.defineESModuleGetters(lazy, {
  BrowserWindowTracker: "resource:///modules/BrowserWindowTracker.sys.mjs",
  PrivateBrowsingUtils: "resource://gre/modules/PrivateBrowsingUtils.sys.mjs",
  ZenLittleWindow:
    "resource:///modules/zen/littlewindow/ZenLittleWindow.sys.mjs",
});

const MOST_RECENT_SPACE_ROUTE = "most-recent-space";
const LITTLE_WINDOW_ROUTE = "little-window";

class nsZenSpaceRoutingManager {
  #file = null;
  #loaded = null;
  #saveFilename = "zen-space-routing.jsonlz4";
  #routesRevision = 0;
  #syncedRevision = -1;

  static SKIP_TYPE = {
    NONE: "none",
    SKIPPED_TAB: "skipped_tab",
    RESTORED_TAB: "restored_tab",
  };

  constructor() {
    this.#loaded = this.#readFromDisk();
  }

  /**
   * Callback that will be executed from tabbrowser.js
   * This method can be used to stop the tab from being created.
   *
   * @param {string} uriString - The URI as a string
   * @param {object} options - The tab creation options
   * @param {Window} win - The window which the tab will be added to
   * @returns {object} Returns an object with { shouldEarlyExit, userContextId, isRouteFound, targetRoute, targetWorkspaceName }
   */
  onBeforeAddTab(uriString, options, win) {
    let userContextId = null;
    let isRouteFound = false;
    let targetRoute = null;
    let targetWorkspaceName = null;

    if (
      this.#shouldSkipProcessing(options, win) !=
      nsZenSpaceRoutingManager.SKIP_TYPE.NONE
    ) {
      return {
        shouldEarlyExit: false,
        userContextId,
        isRouteFound,
        targetRoute,
        targetWorkspaceName,
      };
    }

    targetRoute = this.routeUri(uriString, options);
    switch (targetRoute) {
      case "most-recent-space":
        break;
      default: {
        const targetWorkspace =
          win.gZenWorkspaces.getWorkspaceFromId(targetRoute);

        if (targetWorkspace) {
          userContextId = targetWorkspace.containerTabId;
          isRouteFound = true;
          targetWorkspaceName = targetWorkspace.name;
        }
      }
    }

    return {
      shouldEarlyExit: false,
      userContextId,
      isRouteFound,
      targetRoute,
      targetWorkspaceName,
    };
  }

  /**
   * Resolves the container a startup URI from another application belongs in,
   * so Tabbrowser can hand it to the initial tab.
   *
   * @param {Window} win - The browser window receiving the startup URI
   * @returns {number|null} The container to use, or null to leave it alone
   */
  getStartupUserContextId(win) {
    try {
      const targetRoute = this.#startupExternalRoute(win);
      if (!targetRoute) {
        return null;
      }

      const workspace =
        win.gZenWorkspaces.getWorkspaceFromId(targetRoute) ??
        win.gZenWorkspaces
          .getWorkspaces(true)
          .find((space) => space.uuid === targetRoute);
      return workspace?.containerTabId ?? null;
    } catch (err) {
      console.error("[ZenSpaceRouting]: Error routing the startup URI:", err);
      return null;
    }
  }

  /**
   * The space an externally supplied startup URI is configured to land in, or
   * null when Firefox's usual handling should be left alone.
   *
   * @param {Window} win - The browser window receiving the startup URI
   * @returns {string|null} The destination space's id, or null
   */
  #startupExternalRoute(win) {
    const extraOptions = win.arguments?.[1];
    if (
      !(extraOptions instanceof Ci.nsIPropertyBag2) ||
      !extraOptions.hasKey("fromExternal") ||
      !extraOptions.getPropertyAsBool("fromExternal")
    ) {
      return null;
    }

    // Resolved synchronously for anything but the homepage, which is never
    // an external link.
    const uriString = win.gBrowserInit.uriToLoadPromise;
    if (typeof uriString != "string") {
      return null;
    }

    const targetRoute = this.routeUri(uriString, { fromExternal: true });
    return this.#isSpaceRoute(targetRoute) ? targetRoute : null;
  }

  /**
   * Moves the initial tab into the space its rule points at, when the startup
   * URI came from another application.
   *
   * @param {Element} initialTab - The tab the startup URI was loaded into
   * @param {Window} win - The browser window receiving the startup URI
   * @returns {Promise<void>} Resolved once the tab has been routed
   */
  async routeStartupTab(initialTab, win) {
    const targetRoute = this.#startupExternalRoute(win);
    if (!targetRoute) {
      return;
    }

    await this.#routeToWorkspace(targetRoute, initialTab, false, win);
  }

  /**
   * Callback that will be executed from tabbrowser.js
   *
   * @param {string} uriString - The URI as a string
   * @param {Element} newTab - The tab element
   * @param {object} options - The tab creation options
   * @param {Window} win - The window which the tab was added to
   * @param {object} [beforeResult] - The result returned by onBeforeAddTab for
   *   this tab. When present its precomputed targetRoute is reused instead of
   *   running routeUri() a second time.
   */
  onAfterAddTab(uriString, newTab, options, win, beforeResult) {
    const targetRoute = beforeResult?.targetRoute;
    if (!targetRoute) {
      return;
    }

    this.#routeToWorkspace(targetRoute, newTab, options.inBackground, win);
  }

  shouldDeferTabSelection(beforeResult, win) {
    return (
      beforeResult.isRouteFound &&
      beforeResult.targetRoute !== win.gZenWorkspaces.activeWorkspace &&
      this.#isMostRecentBrowserWindow(win)
    );
  }

  /**
   * Decides whether an in-place top-level navigation should be pulled out of
   * the current tab and re-opened in a new tab, so that addTab()'s routing can
   * move it into the space its rule points at.
   *
   * Only navigations whose rule targets a *different* space than the one the
   * navigating tab already lives in are redirected. Staying put when the tab is
   * already in the destination space keeps normal browsing in place and also
   * prevents the freshly routed tab from being redirected again (infinite loop).
   *
   * @param {string} uriString - The destination URI
   * @param {string|null} currentWorkspaceId - The zen-workspace-id of the navigating tab
   * @param {Window} win - The owning browser window
   * @returns {boolean} True when the navigation should open in a new routed tab
   */
  shouldRedirectNavigation(uriString, currentWorkspaceId, win) {
    return !!this.getRedirectTargetWorkspaceId(
      uriString,
      currentWorkspaceId,
      win,
    );
  }

  /**
   * Resolves the destination space for an in-place top-level navigation, or
   * null when the navigation should be left alone (no rule, the destination is
   * "most-recent-space", the tab already lives there, or the space is gone).
   *
   * @param {string} uriString - The destination URI
   * @param {string|null} currentWorkspaceId - The zen-workspace-id of the navigating tab
   * @param {Window} win - The owning browser window
   * @returns {string|null} The target workspace id, or null to leave the navigation in place
   */
  getRedirectTargetWorkspaceId(uriString, currentWorkspaceId, win) {
    if (!win?.gZenWorkspaces?.workspaceEnabled) {
      return null;
    }

    const targetRoute = this.routeUri(uriString, { fromExternal: false });

    // No specific destination, or the tab is already where the rule points.
    if (
      !this.#isSpaceRoute(targetRoute) ||
      targetRoute === currentWorkspaceId
    ) {
      return null;
    }

    // Only redirect when the destination space actually exists.
    return win.gZenWorkspaces.getWorkspaceFromId(targetRoute)
      ? targetRoute
      : null;
  }

  /**
   * Picks the browser window an externally opened URI should be handed to.
   *
   * @param {nsIURI} uri - The URI about to be opened
   * @param {Window} defaultWindow - The window Firefox picked
   * @returns {Window} The window the URI should be opened in
   */
  getWindowForExternalUri(uri, defaultWindow) {
    try {
      const targetRoute = this.routeUri(uri?.spec, { fromExternal: true });
      if (
        !this.#isSpaceRoute(targetRoute) ||
        this.#isDisplayingWorkspace(defaultWindow, targetRoute)
      ) {
        return defaultWindow;
      }

      const isPrivate =
        lazy.PrivateBrowsingUtils.isWindowPrivate(defaultWindow);
      if (isPrivate) {
        return defaultWindow;
      }
      const candidates = lazy.BrowserWindowTracker.getOrderedWindows({
        private: isPrivate,
      });
      for (const win of candidates) {
        if (
          win !== defaultWindow &&
          this.#isDisplayingWorkspace(win, targetRoute)
        ) {
          return win;
        }
      }
    } catch (err) {
      console.error(
        "[ZenSpaceRouting]: Error picking a window for an external URI:",
        err,
      );
    }

    return defaultWindow;
  }

  /**
   * @param {nsIURI} uri - A URI another application asked to have opened
   * @returns {boolean} Whether it belongs in a little window rather than in
   *   a space. Always false until the routes have been read.
   */
  shouldOpenExternalUriInLittleWindow(uri) {
    return (
      !!uri &&
      !!this.#file?.dataReady &&
      this.routeUri(uri.spec, { fromExternal: true }) === LITTLE_WINDOW_ROUTE
    );
  }

  /**
   * On Windows, the windows of other virtual desktops are not ones a link
   * from another application gets opened in. A little window only needs one
   * to open from though, so that no regular window has to be opened here.
   *
   * @param {nsIURI} uri - The URI about to be opened
   * @returns {Window|null} A regular window of another virtual desktop when
   *   the URI goes to a little window, which opens on the current one.
   */
  getOpenerOnAnotherDesktop(uri) {
    if (!this.shouldOpenExternalUriInLittleWindow(uri)) {
      return null;
    }
    const win = lazy.BrowserWindowTracker.getTopWindow({
      private: false,
      allowFromInactiveWorkspace: true,
    });
    return win && !lazy.PrivateBrowsingUtils.isWindowPrivate(win) ? win : null;
  }

  /**
   * Opens an externally opened URI in a little window, when that is where
   * links from other applications are set to go.
   *
   * @param {nsIURI} uri - The URI about to be opened
   * @param {Window} defaultWindow - The window Firefox picked
   * @param {nsIPrincipal} triggeringPrincipal - The principal to load it with
   * @returns {boolean} Whether a little window took the URI
   */
  openExternalUriInLittleWindow(uri, defaultWindow, triggeringPrincipal) {
    try {
      if (
        lazy.PrivateBrowsingUtils.isWindowPrivate(defaultWindow) ||
        !this.shouldOpenExternalUriInLittleWindow(uri)
      ) {
        return false;
      }
      return !!lazy.ZenLittleWindow.open({
        openerWindow: defaultWindow,
        url: uri.spec,
        triggeringPrincipal,
        fromAnotherApplication: true,
      });
    } catch (err) {
      console.error(
        "[ZenSpaceRouting]: Error opening an external URI in a little window:",
        err,
      );
      return false;
    }
  }

  /**
   * Takes an externally opened URI off the hands of the window Firefox
   * picked for it, when it may belong in a little window.
   *
   * @param {nsIURI} uri - The URI about to be opened
   * @param {Window} defaultWindow - The window Firefox picked
   * @param {nsIPrincipal} triggeringPrincipal - The principal to load it with
   * @returns {boolean} Whether the URI was taken
   */
  handleExternalUri(uri, defaultWindow, triggeringPrincipal) {
    if (lazy.PrivateBrowsingUtils.isWindowPrivate(defaultWindow)) {
      return false;
    }
    if (this.#file?.dataReady && defaultWindow.gZenStartup?.isReady) {
      return this.openExternalUriInLittleWindow(
        uri,
        defaultWindow,
        triggeringPrincipal,
      );
    }
    this.openExternalUrisAfterStartup([
      { uri, principal: triggeringPrincipal },
    ]);
    return true;
  }

  get takesExternalUrisWithoutWindow() {
    return true;
  }

  async openExternalUrisAfterStartup(entries) {
    try {
      const [win] = await Promise.all([
        this.#regularWindowReady(),
        this.#loaded,
      ]);
      for (const { uri, principal } of entries) {
        if (this.openExternalUriInLittleWindow(uri, win, principal)) {
          continue;
        }
        this.getWindowForExternalUri(uri, win).browserDOMWindow.openURI(
          uri,
          null,
          Ci.nsIBrowserDOMWindow.OPEN_DEFAULTWINDOW,
          Ci.nsIBrowserDOMWindow.OPEN_EXTERNAL,
          principal,
        );
      }
    } catch (err) {
      console.error(
        "[ZenSpaceRouting]: Error opening external URIs after startup:",
        err,
      );
    }
  }

  /**
   * @returns {Promise<Window>} A regular window that has finished starting
   *   up. At launch the one the caller just opened is not a top window yet,
   *   only a pending one.
   */
  async #regularWindowReady() {
    const options = { private: false, allowFromInactiveWorkspace: true };
    const win =
      lazy.BrowserWindowTracker.getTopWindow(options) ??
      (await lazy.BrowserWindowTracker.getPendingWindow(options));
    await win.delayedStartupPromise;
    await win.gZenStartup.promiseInitialized;
    return win;
  }

  /**
   * @param {string} route - What routeUri() gave
   * @returns {boolean} Whether the route names a space, rather than leaving
   *   the choice of one to wherever the URI ends up
   */
  #isSpaceRoute(route) {
    return route !== MOST_RECENT_SPACE_ROUTE && route !== LITTLE_WINDOW_ROUTE;
  }

  /**
   * Checks whether a window is a usable routing destination that already
   * displays the given space.
   *
   * @param {Window} win - The candidate window
   * @param {string} workspaceId - The space the URI routes to
   * @returns {boolean} True when the window currently displays that space
   * @private
   */
  #isDisplayingWorkspace(win, workspaceId) {
    return (
      !!win &&
      !win.closed &&
      !!win.toolbar?.visible &&
      !!win.gZenStartup?.isReady &&
      !!win.gZenWorkspaces?.workspaceEnabled &&
      win.gZenWorkspaces.activeWorkspace === workspaceId
    );
  }

  /**
   * Whether a matched route's destination container should replace the one the
   * new tab would otherwise get.
   *
   * @param {number|undefined} userContextId - The container the tab would inherit
   * @param {boolean} fromExternal - True when the link came from outside the browser
   * @param {Window} win - The window the tab is being added to
   * @returns {boolean} True when the route's container should be applied
   */
  shouldUseRouteContainer(userContextId, fromExternal, win) {
    const workspaces = win?.gZenWorkspaces;
    const activeContainer = workspaces?.workspaceEnabled
      ? (workspaces.getActiveWorkspaceFromCache()?.containerTabId ?? 0)
      : null;
    return zenRust("useContainer", {
      userContextId:
        typeof userContextId === "undefined" ? null : (userContextId ?? 0),
      fromExternal: !!fromExternal,
      activeContainer,
    });
  }

  /**
   * Checks if the tab should be processed or not
   *
   * @param {object} options - The tab creation options
   * @param {Window} win - The owning window
   * @returns {SKIP_TYPE} The type of skip or null if not skipped
   */
  #shouldSkipProcessing(options, win) {
    return zenRust("skipTab", {
      options: {
        skipRoute: !!options?.skipRoute,
        pinned: !!options?.pinned,
        tabGroup: !!options?.tabGroup,
        fromExternal: !!options?.fromExternal,
      },
      startupReady: !!win?.gZenStartup?.isReady,
    });
  }

  /**
   * Will route the given tab to a space if a rule applies
   *
   * @param {string} targetRoute - The precomputed route for the tab
   * @param {Element} newTab - The tab element
   * @param {boolean} inBackground - True if tab opened in background
   * @param {Window} win - The window which the tab was added to
   * @private
   */
  async #routeToWorkspace(targetRoute, newTab, inBackground, win) {
    try {
      if (!newTab || !newTab.parentNode) {
        return;
      }

      switch (targetRoute) {
        case "most-recent-space":
          break;

        default: {
          const workspaces = win?.gZenWorkspaces;
          const targetWorkspace = workspaces?.getWorkspaceFromId?.(targetRoute);

          if (targetWorkspace) {
            workspaces.moveTabToWorkspace(newTab, targetWorkspace.uuid);

            if (this.#isMostRecentBrowserWindow(win)) {
              win.gZenWorkspaces.lastSelectedWorkspaceTabs[
                targetWorkspace.uuid
              ] = newTab;

              if (!inBackground) {
                await win.gZenWorkspaces.changeWorkspace(targetWorkspace);
              }
            }
          }
        }
      }
    } catch (err) {
      console.error("[ZenSpaceRouting]: Error moving tab to workspace:", err);
    }
  }

  #isMostRecentBrowserWindow(win) {
    return win === Services.wm.getMostRecentWindow("navigator:browser");
  }

  /**
   * This will give the id of the workspace this uri will
   * route to, or "most-recent-space"
   *
   * @param {string} uriString - The uri which will be routed
   * @param {object} options - The tab creation options
   * @returns {string} Route instructions
   */
  routeUri(uriString, options = {}) {
    const fromExternal = !!options?.fromExternal;
    const routes = this.#file?.data?.routes ?? [];
    const defaultRouteExternal = this.getDefaultExternalRoute();
    if (!routes.length || typeof uriString !== "string") {
      return fromExternal ? defaultRouteExternal : MOST_RECENT_SPACE_ROUTE;
    }
    const key = String(this.#routesRevision);
    const buildTable = () => ({
      defaultRouteExternal,
      routes: routes.filter(
        (route) =>
          typeof route?.reference === "string" &&
          typeof route.matchType === "string" &&
          typeof route.openIn === "string" &&
          (route.id === undefined || typeof route.id === "string"),
      ),
    });
    if (this.#syncedRevision !== this.#routesRevision) {
      const result = zenRust("cachedRoute", {
        key,
        uri: uriString,
        fromExternal,
        table: buildTable(),
      });
      this.#syncedRevision = this.#routesRevision;
      return result;
    }
    try {
      return zenRust("cachedRoute", {
        key,
        uri: uriString,
        fromExternal,
        table: null,
      });
    } catch {
      const result = zenRust("cachedRoute", {
        key,
        uri: uriString,
        fromExternal,
        table: buildTable(),
      });
      this.#syncedRevision = this.#routesRevision;
      return result;
    }
  }

  /**
   * Checks if a given rule matches a uriString
   *
   * @param {string} uriString - The uri
   * @param {object} route - The route
   * @returns {boolean} True if the rule matches
   */
  isRouteMatching(uriString, route) {
    if (
      typeof uriString !== "string" ||
      typeof route?.reference !== "string" ||
      typeof route.matchType !== "string"
    ) {
      return false;
    }
    return zenRust("matches", {
      uri: uriString,
      route: { reference: route.reference, matchType: route.matchType },
    });
  }

  /**
   * Shows the routes, which live in the library.
   *
   * @param {Window} parentWindow - The window to show them in
   */
  openSpaceRoutingSettings(parentWindow) {
    // The library is a custom element of the window it belongs to, which is
    // the only place a shared module can reach it from.
    parentWindow.customElements.get("zen-library")?.toggle("space-routing");
  }

  /**
   * @returns {object} Returns a new empty Space Routing route
   */
  getEmptyRoute() {
    return {
      id: crypto.randomUUID(),
      reference: "",
      openIn: "most-recent-space",
      matchType: "contains",
    };
  }

  /**
   * @returns {Array<object>} A copy of the routes list
   */
  getAllRoutes() {
    if (!this.#file?.data?.routes) {
      return [];
    }
    return structuredClone(this.#file.data.routes);
  }

  /**
   * Returns a specific route
   *
   * @param {string} id - The ID of the given route
   * @returns {object|null} The route, or null if no route has the given id
   */
  getRoute(id) {
    const idx = this.#file.data.routes.findIndex((r) => r.id === id);
    if (idx === -1) {
      return null;
    }
    return structuredClone(this.#file.data.routes[idx]);
  }

  /**
   * Will update an existing route
   *
   * @param {object} route - The updated route
   */
  updateRoute(route) {
    const idx = this.#file.data.routes.findIndex((r) => r.id === route.id);
    if (idx === -1) {
      return;
    }
    this.#file.data.routes[idx] = structuredClone(route);
    this.#routesRevision++;
  }

  /**
   * Creates a new route and returns it
   *
   * @returns {object} Returns the empty route
   */
  createNewRoute() {
    const newRoute = this.getEmptyRoute();
    this.#file.data.routes.push(newRoute);
    this.#routesRevision++;

    return structuredClone(newRoute);
  }

  /**
   * Removes an existing route with the given id
   *
   * @param {string} id - The given id
   */
  removeRoute(id) {
    const objWithIdIndex = this.#file.data.routes.findIndex((r) => r.id === id);
    if (objWithIdIndex === -1) {
      return;
    }
    this.#file.data.routes.splice(objWithIdIndex, 1);
    this.#routesRevision++;
  }

  /**
   * @returns {string} Returns the default route type for external links
   */
  getDefaultExternalRoute() {
    return this.#file?.data?.defaultRouteExternal ?? LITTLE_WINDOW_ROUTE;
  }

  /**
   * @param {string} routeType - Sets the default route type for external links
   */
  setDefaultExternalRoute(routeType) {
    this.#file.data.defaultRouteExternal = routeType;
    this.#routesRevision++;
  }

  /**
   * Saves all routes. The list of
   * routes is stripped of empty routes
   * before being saved
   */
  saveRoutes() {
    this.#file.data.routes = this.#file.data.routes.filter(
      (route) => route.reference.trim() !== "",
    );
    this.#routesRevision++;
    this.#writeToDisk();
  }

  /**
   * Writes the Space Routing data back onto the disk.
   *
   * @private
   */
  #writeToDisk() {
    this.#file.saveSoon();
  }

  /**
   * Reads Space Routing data from disk and decompresses it.
   *
   * @returns {Promise<Map>} A promise that resolves to an array of Space Routing rules.
   * @private
   */
  async #readFromDisk() {
    this.#file = new JSONFile({
      path: this.#storePath,
      compression: "lz4",

      dataPostProcessor(data) {
        if (!data || typeof data !== "object") {
          data = {};
        }
        if (!Array.isArray(data.routes)) {
          data.routes = [];
        }
        if (typeof data.defaultRouteExternal !== "string") {
          delete data.defaultRouteExternal;
        }
        return data;
      },
    });

    await this.#file.load();
    this.#routesRevision++;
  }

  /**
   * Gets the file path where Space Routing data is stored in the user's profile directory.
   *
   * @returns {string} The full path to the Space Routing storage file.
   * @private
   */
  get #storePath() {
    const profilePath = PathUtils.profileDir;
    return PathUtils.join(profilePath, this.#saveFilename);
  }
}

export const gZenSpaceRoutingManager = new nsZenSpaceRoutingManager();
