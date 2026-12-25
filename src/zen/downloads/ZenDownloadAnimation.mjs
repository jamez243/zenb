// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

import {
  nsZenDOMOperatedFeature,
  nsZenMultiWindowFeature,
} from "chrome://browser/content/zen-components/ZenCommonUtils.mjs";
import { zenRust } from "resource:///modules/ZenRust.sys.mjs";

class nsZenDownloadAnimation extends nsZenDOMOperatedFeature {
  async init() {
    await this.#setupDownloadListeners();
  }

  async #setupDownloadListeners() {
    try {
      const Downloads = window.Downloads;
      const list = await Downloads.getList(Downloads.ALL);
      if (window.closed) {
        return;
      }
      const view = {
        onDownloadAdded: this.#handleNewDownload.bind(this),
      };
      window.addEventListener("unload", () => list.removeView(view), {
        once: true,
      });
      list.addView(view);
    } catch (error) {
      console.error(
        `[${nsZenDownloadAnimation.name}] Failed to set up download animation listeners: ${error}`
      );
    }
  }

  #handleNewDownload() {
    if (
      !Services.prefs.getBoolPref("zen.downloads.download-animation") ||
      window.gZenLittleWindow ||
      !nsZenMultiWindowFeature.isActiveWindow
    ) {
      return;
    }

    if (!gZenUIManager._lastClickPosition) {
      console.warn(
        `[${nsZenDownloadAnimation.name}] No recent click position available for animation`
      );
      return;
    }

    this.#animateDownload(gZenUIManager._lastClickPosition);
  }

  #animateDownload(startPosition) {
    let animationElement = document.querySelector("zen-download-animation");

    if (!animationElement) {
      animationElement = document.createElement("zen-download-animation");
      document.body.appendChild(animationElement);
    }

    animationElement.initializeAnimation(startPosition);
  }
}

class nsZenDownloadAnimationElement extends HTMLElement {
  #boxAnimationElement = null;
  #boxAnimationTimeoutId = null;
  #isBoxAnimationRunning = false;

  constructor() {
    super();
    this.attachShadow({ mode: "open" });
    this.#loadArcStyles();
  }

  #loadArcStyles() {
    try {
      const link = document.createElement("link");
      link.setAttribute("rel", "stylesheet");
      link.setAttribute(
        "href",
        "chrome://browser/content/zen-styles/zen-download-arc-animation.css"
      );
      this.shadowRoot.appendChild(link);
    } catch (error) {
      console.error(
        `[${nsZenDownloadAnimationElement.name}] Error loading arc styles: ${error}`
      );
    }
  }

  async initializeAnimation(startPosition) {
    if (!startPosition) {
      console.warn(
        `[${nsZenDownloadAnimationElement.name}] No start position provided, skipping animation`
      );
      return;
    }

    // Determine animation target position
    const { endPosition, isDownloadButtonVisible } =
      this.#determineEndPosition();
    const areTabsPositionedRight = this.#areTabsOnRightSide();

    // Create and prepare the arc animation element
    const arcAnimationElement = this.#createArcAnimationElement(startPosition);

    // Compute arc animation sequence in Rust.
    const arcSequence = zenRust("motionDownloadArcSequence", {
      startX: startPosition.clientX,
      startY: startPosition.clientY,
      endX: endPosition.clientX,
      endY: endPosition.clientY,
      viewportHeight: window.innerHeight,
    });

    // Start the download animation
    await this.#startDownloadAnimation(
      areTabsPositionedRight,
      isDownloadButtonVisible,
      arcAnimationElement,
      arcSequence
    );
  }

  #areTabsOnRightSide() {
    return zenRust("motionDownloadTabsOnRight", {
      popupPosition: Services.prefs.getIntPref(
        "zen.downloads.icon-popup-position",
        0
      ),
      verticalRightSide: Services.prefs.getBoolPref(
        "zen.tabs.vertical.right-side"
      ),
    });
  }

  #determineEndPosition() {
    const downloadsButton = [
      document.getElementById("zen-library-button"),
      document.getElementById("downloads-button"),
    ].find(button => button && this.#isElementVisible(button));
    const isDownloadButtonVisible = !!downloadsButton;

    let endPosition = { clientX: 0, clientY: 0 };

    if (isDownloadButtonVisible) {
      // Use download button as target
      const buttonRect = downloadsButton.getBoundingClientRect();
      endPosition = {
        clientX: buttonRect.left + buttonRect.width / 2,
        clientY: buttonRect.top + buttonRect.height / 2,
      };
    } else {
      // Use alternative position at bottom of wrapper
      const areTabsPositionedRight = this.#areTabsOnRightSide();
      const wrapper = document.getElementById("zen-main-app-wrapper");
      const wrapperRect = wrapper.getBoundingClientRect();

      endPosition = {
        clientX: areTabsPositionedRight
          ? wrapperRect.right - 42
          : wrapperRect.left + 42,
        clientY: wrapperRect.bottom - 40,
      };
    }

    return { endPosition, isDownloadButtonVisible };
  }

  #createArcAnimationElement(startPosition) {
    const arcAnimationHTML = `
            <box class="zen-download-arc-animation">
              <box class="zen-download-arc-animation-inner-circle">
                <html:div class="zen-download-arc-animation-icon"></html:div>
              </box>
            </box>
          `;

    const fragment = window.MozXULElement.parseXULToFragment(arcAnimationHTML);
    const animationElement = fragment.querySelector(
      ".zen-download-arc-animation"
    );

    Object.assign(animationElement.style, {
      left: `${startPosition.clientX}px`,
      top: `${startPosition.clientY}px`,
      transform: "translate(-50%, -50%)",
    });

    this.shadowRoot.appendChild(animationElement);

    return animationElement;
  }

  async #startDownloadAnimation(
    areTabsPositionedRight,
    isDownloadButtonVisible,
    arcAnimationElement,
    sequence
  ) {
    try {
      if (!isDownloadButtonVisible) {
        this.#startBoxAnimation(areTabsPositionedRight);
      }

      await gZenUIManager.motion.animate(arcAnimationElement, sequence, {
        duration:
          Services.prefs.getIntPref(
            "zen.downloads.download-animation-duration"
          ) / 1000,
        easing: "cubic-bezier(0.37, 0, 0.63, 1)",
        fill: "forwards",
      });

      this.#cleanArcAnimation(arcAnimationElement);
    } catch (error) {
      console.error(
        "[nsZenDownloadAnimationElement] Error in animation sequence:",
        error
      );
      this.#cleanArcAnimation(arcAnimationElement);
    }
  }

  #cleanArcAnimation(element) {
    element.remove();
  }

  async #startBoxAnimation(areTabsPositionedRight) {
    // If animation is already in progress, don't start a new one
    if (this.#isBoxAnimationRunning) {
      console.warn(
        `[${nsZenDownloadAnimationElement.name}] Box animation already running, skipping new request.`
      );
      return;
    }

    if (this.#boxAnimationElement) {
      clearTimeout(this.#boxAnimationTimeoutId);
      this.#boxAnimationTimeoutId = setTimeout(
        () => this.#finishBoxAnimation(areTabsPositionedRight),
        this.#getBoxAnimationDurationMs()
      );
      return;
    }

    const wrapper = document.getElementById("zen-main-app-wrapper");
    if (!wrapper) {
      console.warn(
        `[${nsZenDownloadAnimationElement.name}] Cannot start box animation, Wrapper element not found`
      );
      return;
    }

    this.#isBoxAnimationRunning = true;

    try {
      const boxAnimationHTML = `
            <box class="zen-download-box-animation">
              <html:div class="zen-download-box-animation-icon"></html:div>
            </box>
          `;

      const sideProp = areTabsPositionedRight ? "right" : "left";

      const fragment =
        window.MozXULElement.parseXULToFragment(boxAnimationHTML);
      this.#boxAnimationElement = fragment.querySelector(
        ".zen-download-box-animation"
      );

      Object.assign(this.#boxAnimationElement.style, {
        bottom: "24px",
        transform: "scale(0.8)",
        [sideProp]: "-50px",
      });

      wrapper.appendChild(this.#boxAnimationElement);

      await gZenUIManager.motion.animate(
        this.#boxAnimationElement,
        {
          [sideProp]: "34px",
          opacity: 1,
          transform: "scale(1.1)",
        },
        {
          duration: 0.35,
          easing: "ease-out",
        }
      ).finished;

      await gZenUIManager.motion.animate(
        this.#boxAnimationElement,
        {
          [sideProp]: "24px",
          transform: "scale(1)",
        },
        {
          duration: 0.2,
          easing: "ease-in-out",
        }
      ).finished;

      clearTimeout(this.#boxAnimationTimeoutId);
      this.#boxAnimationTimeoutId = setTimeout(
        () => this.#finishBoxAnimation(areTabsPositionedRight),
        this.#getBoxAnimationDurationMs()
      );
    } catch (error) {
      console.error(
        `[${nsZenDownloadAnimationElement.name}] Error during box entry animation: ${error}`
      );
      this.#cleanBoxAnimation();
    } finally {
      this.#isBoxAnimationRunning = false;
    }
  }

  #getBoxAnimationDurationMs() {
    return (
      Services.prefs.getIntPref("zen.downloads.download-animation-duration") +
      200
    );
  }

  async #finishBoxAnimation(areTabsPositionedRight) {
    clearTimeout(this.#boxAnimationTimeoutId);
    this.#boxAnimationTimeoutId = null;

    if (!this.#boxAnimationElement || this.#isBoxAnimationRunning) {
      if (!this.#boxAnimationElement) {
        this.#cleanBoxAnimationState();
      }
      return;
    }

    this.#isBoxAnimationRunning = true;

    try {
      const sideProp = areTabsPositionedRight ? "right" : "left";

      await gZenUIManager.motion.animate(
        this.#boxAnimationElement,
        {
          transform: "scale(0.9)",
        },
        {
          duration: 0.15,
          easing: "ease-in",
        }
      ).finished;

      await gZenUIManager.motion.animate(
        this.#boxAnimationElement,
        {
          [sideProp]: "-50px",
          opacity: 0,
          transform: "scale(0.8)",
        },
        {
          duration: 0.3,
          easing: "cubic-bezier(0.5, 0, 0.75, 0)",
        }
      ).finished;
    } catch (error) {
      console.warn(
        `[${nsZenDownloadAnimationElement.name}] Error during box exit animation: ${error}`
      );
    } finally {
      this.#cleanBoxAnimation();
    }
  }

  #cleanBoxAnimationState() {
    this.#boxAnimationElement = null;
    if (this.#boxAnimationTimeoutId) {
      clearTimeout(this.#boxAnimationTimeoutId);
      this.#boxAnimationTimeoutId = null;
    }
    this.#isBoxAnimationRunning = false;
  }

  #cleanBoxAnimation() {
    if (this.#boxAnimationElement && this.#boxAnimationElement.isConnected) {
      try {
        this.#boxAnimationElement.remove();
      } catch (error) {
        console.error(
          `[${nsZenDownloadAnimationElement.name}] Error removing box animation element: ${error}`,
          error
        );
      }
    }
    this.#cleanBoxAnimationState();
  }

  #isElementVisible(element) {
    if (!element) {
      return false;
    }

    const rect = element.getBoundingClientRect();

    // Element must be in the viewport (1 instead of 0 to exclude overflow (0,0)).
    return zenRust("motionIsRectVisible", {
      top: rect.top,
      left: rect.left,
      bottom: rect.bottom,
      right: rect.right,
      viewportWidth: window.innerWidth,
      viewportHeight: window.innerHeight,
    });
  }
}

customElements.define("zen-download-animation", nsZenDownloadAnimationElement);

new nsZenDownloadAnimation();
