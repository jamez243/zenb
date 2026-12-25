/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

import { zenRust } from "resource:///modules/ZenRust.sys.mjs";

const lazy = {};

const SVG_NS = "http://www.w3.org/2000/svg";

ChromeUtils.defineESModuleGetters(
  lazy,
  { ZenLibrary: "moz-src:///zen/library/ZenLibrary.mjs" },
  { global: "current" }
);

export class ZenSpaceAddSwipe {
  #progressVal = 0;
  #element = null;
  #progressBadge = null;
  #progressArc = null;
  #backgroundGradient = null;
  #swipeOngoing = false;
  #hiddenForSwipe = [];

  static SUCCESS_THRESHOLD = 0.8;
  static SUCCESS_VELOCITY_CONTRIBUTION = 0;

  #applyVisuals(result) {
    this.#progressVal = result.progress;
    this.#element.style.translate = `${result.translateXPct}% 0`;
    this.#backgroundGradient.style.scale = `${result.entryProgress} 3`;
    this.#backgroundGradient.style.opacity = `${result.entryProgress}`;
    this.#progressArc.style.strokeDasharray = `${result.strokeDasharrayPct} 100`;

    if (result.toggledReady) {
      this.#element.toggleAttribute("readytoadd");
      // eslint-disable-next-line mozilla/valid-services
      Services.zen.playHapticFeedback();
    }

    const currentWorkspace = gZenWorkspaces.getActiveWorkspaceFromCache();
    gZenWorkspaces._organizeWorkspaceStripLocations(
      currentWorkspace,
      true,
      result.stripTranslateX
    );
  }

  set #progress(value) {
    if (!this.#element) {
      return;
    }
    this.#applyVisuals(
      zenRust("motionAddSwipeVisuals", {
        value,
        tabsOnRight: this.#tabsOnRight,
        prevProgress: this.#progressVal,
      })
    );
  }

  get #tabsOnRight() {
    return gZenVerticalTabsManager._prefsRightSide;
  }

  get #progress() {
    return this.#progressVal;
  }

  get #libraryOnRight() {
    return lazy.ZenLibrary.libraryOnRight;
  }

  /**
   * Whether the space add element should show for a swipe starting now. The
   * swipe manager asks once per swipe and remembers the answer itself.
   *
   * @returns {boolean} True if it should show
   */
  readySwipeAddSpace() {
    const spaces = gZenWorkspaces.getWorkspaces();
    const current = gZenWorkspaces.getActiveWorkspaceFromCache();
    const libraryEnabled = Services.prefs.getBoolPref("zen.library.enabled");
    const libraryOnRight = lazy.ZenLibrary.libraryOnRight;

    return (
      spaces.indexOf(current) === (libraryOnRight ? 0 : spaces.length - 1) &&
      libraryEnabled &&
      gZenWorkspaces.shouldSwipeEdgeActions &&
      !gZenWorkspaces.creatingWorkspaceId
    );
  }

  /**
   * Reset the swipe to avoid the following swipe
   * to be stuck during the cancel animation
   */
  swipeReset() {
    if (this.#progress != 0) {
      this.#progress = 0;
      this.#afterSwipeAction();
    }
  }

  /**
   * Callback for when a swipe action is started.
   */
  startSwipe() {
    this.#addElement();
    this.#progress = 0;

    this.#swipeOngoing = true;
    this.#hideNextSpaceChild();
  }

  endSwipe() {
    this.#progress = 0;
    gZenWorkspaces.openWorkspaceCreation();
  }

  /**
   * Calculates the correct progress based on the
   * swipe's gesture amount and updates the
   * swipe progress with additional rubber banding.
   *
   * @param {number} gestureAmount - The swipe's gesture amount
   */
  swipeProgress(gestureAmount) {
    if (!this.#element) {
      return;
    }
    this.#applyVisuals(
      zenRust("motionAddSwipeProgress", {
        gestureAmount,
        libraryOnRight: this.#libraryOnRight,
        tabsOnRight: this.#tabsOnRight,
        prevProgress: this.#progressVal,
      })
    );
  }

  /**
   * Callback for whenever the cancel
   * swipe animation is completed.
   */
  onSwipeAnimationEnd() {
    this.#progress = 0;
    this.#afterSwipeAction();
  }

  #afterSwipeAction() {
    if (!this.#swipeOngoing) {
      return;
    }
    this.#swipeOngoing = false;

    this.#destroyElement();
    this.#restoreNextSpaceChild();
  }

  #hideNextSpaceChild() {
    const current = gZenWorkspaces.getActiveWorkspaceFromCache();
    const currentElement = gZenWorkspaces.workspaceElement(current.uuid);

    for (const space of document.querySelectorAll("zen-workspace")) {
      if (space !== currentElement) {
        this.#hideDuringSwipe(space);
      }
    }
    for (const essentials of document.querySelectorAll(
      "#zen-essentials .zen-workspace-tabs-section"
    )) {
      if (essentials.getAttribute("container") != current.containerTabId) {
        this.#hideDuringSwipe(essentials);
      }
    }
  }

  #hideDuringSwipe(element) {
    element.style.opacity = "0";
    this.#hiddenForSwipe.push(element);
  }

  #restoreNextSpaceChild() {
    for (const element of this.#hiddenForSwipe) {
      element.style.removeProperty("opacity");
    }
    this.#hiddenForSwipe = [];
  }

  #addElement() {
    if (this.#element) {
      return;
    }

    const container = document.createElement("div");
    container.className = "zen-swipe-add-space-container";

    this.#backgroundGradient = document.createElement("div");
    this.#backgroundGradient.className = "zen-swipe-add-space-background";

    this.#progressBadge = document.createElement("div");
    this.#progressBadge.className =
      "zen-swipe-add-space-progress-badge no-squircles";
    container.append(this.#progressBadge);

    this.#progressBadge.append(this.#buildProgressRing());

    const plusIcon = document.createElement("span");
    plusIcon.className = "zen-swipe-add-space-icon";
    this.#progressBadge.append(plusIcon);

    this.#element = container;

    const navbar = document.getElementById("tabbrowser-tabs");
    navbar.append(this.#element);
    navbar.append(this.#backgroundGradient);
  }

  /**
   * The badge's progress, as an arc the stylesheet strokes and the swipe
   * dashes. "pathLength" makes the circle 100 units long, so that the dashes
   * can be the percentage of the way there.
   *
   * @returns {SVGElement} The ring to put behind the icon
   */
  #buildProgressRing() {
    const ring = document.createElementNS(SVG_NS, "svg");
    ring.setAttribute("class", "zen-swipe-add-space-progress-ring");
    ring.setAttribute("viewBox", "0 0 30 30");
    const arc = document.createElementNS(SVG_NS, "circle");
    arc.setAttribute("class", "zen-swipe-add-space-progress-arc");
    arc.setAttribute("cx", "15");
    arc.setAttribute("cy", "15");
    arc.setAttribute("pathLength", "100");
    ring.append(arc);
    this.#progressArc = arc;
    return ring;
  }

  #destroyElement() {
    this.#element.remove();
    this.#backgroundGradient.remove();
    this.#element = null;
    this.#progressBadge = null;
    this.#progressArc = null;
    this.#backgroundGradient = null;
  }
}
