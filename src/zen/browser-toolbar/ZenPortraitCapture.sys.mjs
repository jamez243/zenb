// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

import { zenRust } from "resource:///modules/ZenRust.sys.mjs";

const THUMBNAIL_SIZE = 64;
const TRANSITION_MS = 250;
const EXPORT_BLUR_SHRINK = 8;
const HUE_TRANSITION_MS = 150;

function rowGradient(context, hue, row, width) {
  const colors = zenRust("portraitGradientColors", { hue });
  const gradient = context.createLinearGradient(0, 0, width, 0);
  gradient.addColorStop(0, colors[`${row}Left`]);
  gradient.addColorStop(1, colors[`${row}Right`]);
  return gradient;
}

/**
 * Frames a screenshot of a pane on a gradient, on a plain colour or on the
 * desktop background, and copies the result.
 */
export class ZenPortraitCapture {
  #window;
  #browser = null;
  #snapshot = null;
  #desktop;
  #mode = "hue";
  #hue = 48;
  #shown = null;
  #transition = null;
  #layers = null;

  constructor(window) {
    this.#window = window;
    this.panel.hidden = false;
    for (const type of ["popupshowing", "popuphidden", "command", "input"]) {
      this.panel.addEventListener(type, this);
    }
  }

  get panel() {
    return this.#window.document.getElementById("zen-browser-toolbar-capture");
  }

  /**
   * Opens the capture panel for a pane, or closes it when it is already open.
   *
   * @param {Element} anchor - The toolbar button to anchor the panel to.
   * @param {XULBrowserElement} browser - The pane to capture.
   */
  async toggle(anchor, browser) {
    const { panel } = this;
    if (panel.state !== "closed") {
      panel.hidePopup();
      return;
    }
    const windowGlobal = browser.browsingContext?.currentWindowGlobal;
    if (!windowGlobal) {
      return;
    }
    this.#browser = browser;
    let snapshot;
    try {
      [snapshot] = await Promise.all([
        windowGlobal.drawSnapshot(
          null,
          this.#window.devicePixelRatio,
          "rgb(255,255,255)"
        ),
        this.#loadDesktop(),
      ]);
    } catch (ex) {
      console.error("ZenPortraitCapture: could not capture the pane:", ex);
      return;
    }
    if (this.#browser !== browser || !anchor.isConnected) {
      snapshot.close();
      return;
    }
    this.#snapshot = snapshot;
    if (this.#mode === "desktop" && !this.#desktop) {
      this.#mode = "hue";
    }
    this.#select(".zen-browser-toolbar-capture-desktop").hidden =
      !this.#desktop;
    this.#select(".zen-browser-toolbar-capture-hue").value = this.#hue;
    this.#updateThumb();
    this.#updateSelection();
    panel.openPopup(anchor, "bottomcenter topcenter");
  }

  handleEvent(event) {
    switch (event.type) {
      case "popupshowing":
        this.#paintPreview();
        break;
      case "popuphidden":
        this.#snapshot?.close();
        this.#snapshot = null;
        this.#browser = null;
        this.#shown = null;
        this.#transition = null;
        this.#layers = null;
        break;
      case "input":
        this.#hue = Number(event.target.value);
        this.#updateThumb();
        if (this.#mode === "hue") {
          this.#animatePreview(HUE_TRANSITION_MS, true);
        } else {
          this.#setMode("hue");
        }
        break;
      case "command":
        this.#onCommand(event.target.classList);
        break;
    }
  }

  #onCommand(classList) {
    if (classList.contains("zen-browser-toolbar-capture-plain")) {
      this.#setMode("plain");
    } else if (classList.contains("zen-browser-toolbar-capture-desktop")) {
      this.#setMode("desktop");
    } else if (classList.contains("zen-browser-toolbar-capture-copy")) {
      this.#copy();
    }
  }

  #select(selector) {
    return this.panel.querySelector(selector);
  }

  #setMode(mode) {
    this.#mode = mode;
    this.#updateSelection();
    this.#animatePreview();
  }

  #animatePreview(duration = TRANSITION_MS, easeOut = false) {
    const transition = {
      from: this.#shown ?? { mode: this.#mode, hue: this.#hue },
      start: this.#window.performance.now(),
    };
    this.#transition = transition;
    const tick = () => {
      if (this.#transition !== transition || !this.#snapshot) {
        return;
      }
      const progress = Math.min(
        1,
        (this.#window.performance.now() - transition.start) / duration
      );
      this.#paintPreview(
        transition.from,
        zenRust("portraitEase", { progress, easeOut })
      );
      if (progress < 1) {
        this.#window.requestAnimationFrame(tick);
      } else {
        this.#transition = null;
      }
    };
    tick();
  }

  #updateSelection() {
    for (const mode of ["plain", "desktop"]) {
      this.#select(`.zen-browser-toolbar-capture-${mode}`).toggleAttribute(
        "selected",
        this.#mode === mode
      );
    }
    this.#select(".zen-browser-toolbar-capture-hue-box").toggleAttribute(
      "selected",
      this.#mode === "hue"
    );
  }

  #updateThumb() {
    this.#select(".zen-browser-toolbar-capture-hue-box").style.setProperty(
      "--zen-browser-toolbar-capture-hue-position",
      String(this.#hue / 360)
    );
  }

  async #loadDesktop() {
    if (this.#desktop !== undefined) {
      return this.#desktop;
    }
    this.#desktop = null;
    try {
      /* eslint-disable mozilla/valid-services */
      const path = Services.zen.getDesktopBackgroundPath();
      if (path) {
        const bytes = await IOUtils.read(path);
        const type = zenRust("portraitDetectMime", {
          header: Array.from(bytes.subarray(0, 4)),
        });
        this.#desktop = await this.#window.createImageBitmap(
          new this.#window.Blob([bytes], { type })
        );
        this.#select(".zen-browser-toolbar-capture-desktop").setAttribute(
          "image",
          this.#thumbnail(this.#desktop)
        );
      }
    } catch (ex) {
      console.error(
        "ZenPortraitCapture: could not load the desktop background:",
        ex
      );
    }
    return this.#desktop;
  }

  #thumbnail(image) {
    const canvas = this.#window.document.createElement("canvas");
    canvas.width = canvas.height = THUMBNAIL_SIZE;
    const context = canvas.getContext("2d");
    const rect = zenRust("portraitCoverRect", {
      targetWidth: THUMBNAIL_SIZE,
      targetHeight: THUMBNAIL_SIZE,
      imageWidth: image.width,
      imageHeight: image.height,
    });
    context.drawImage(image, rect.x, rect.y, rect.width, rect.height);
    return canvas.toDataURL("image/jpeg", 0.8);
  }

  /**
   * Where the page sits in the capture.
   */
  #layout() {
    const snapshot = this.#snapshot;
    const { screen, devicePixelRatio } = this.#window;
    return zenRust("portraitLayout", {
      desktopWidth: this.#desktop?.width ?? null,
      desktopHeight: this.#desktop?.height ?? null,
      screenWidth: screen.width,
      screenHeight: screen.height,
      dpr: devicePixelRatio,
      snapshotWidth: snapshot.width,
      snapshotHeight: snapshot.height,
    });
  }

  #paintPreview(from = null, progress = 1) {
    const canvas = this.#select(".zen-browser-toolbar-capture-preview");
    if (!this.#snapshot) {
      return;
    }
    const cssWidth = canvas.clientWidth;
    if (!cssWidth) {
      return;
    }
    const { width, height } = this.#layout();
    const scale = (cssWidth * this.#window.devicePixelRatio) / width;
    const pixelWidth = Math.round(width * scale);
    const pixelHeight = Math.round(height * scale);
    if (canvas.width !== pixelWidth || canvas.height !== pixelHeight) {
      canvas.width = pixelWidth;
      canvas.height = pixelHeight;
      canvas.style.aspectRatio = `${width} / ${height}`;
    }
    this.#paint(canvas.getContext("2d"), scale, from, progress, true);
  }

  /**
   * The desktop background scaled to the preview, sharp and blurred, drawn
   * once per preview size so slider drags only copy small bitmaps.
   *
   * @param {boolean} blurred
   * @param {number} pixelWidth
   * @param {number} pixelHeight
   * @param {number} blurRadius - In preview pixels.
   * @returns {OffscreenCanvas}
   */
  #desktopLayer(blurred, pixelWidth, pixelHeight, blurRadius) {
    const key = `${pixelWidth}x${pixelHeight}`;
    if (this.#layers?.key !== key) {
      this.#layers = { key };
    }
    const name = blurred ? "blurred" : "sharp";
    if (!this.#layers[name]) {
      const layer = new this.#window.OffscreenCanvas(pixelWidth, pixelHeight);
      const context = layer.getContext("2d");
      if (blurred) {
        context.filter = `blur(${blurRadius}px)`;
      }
      this.#drawCover(context, this.#desktop, pixelWidth, pixelHeight);
      this.#layers[name] = layer;
    }
    return this.#layers[name];
  }

  #drawCover(context, image, width, height) {
    const rect = zenRust("portraitCoverRect", {
      targetWidth: width,
      targetHeight: height,
      imageWidth: image.width,
      imageHeight: image.height,
    });
    context.drawImage(image, rect.x, rect.y, rect.width, rect.height);
  }

  #paint(context, scale, from = null, progress = 1, preview = false) {
    const { width, height, cardX, cardY, cardWidth, cardHeight } =
      this.#layout();
    const radius = cardY * 0.04;
    const outline = Math.max(3 / scale, cardWidth * 0.0045);
    const blurRadius = outline * 2;
    const target = { mode: this.#mode, hue: this.#hue };
    const blend = from && progress < 1;
    const layers = preview
      ? {
          scale,
          blurRadius: blurRadius * scale,
          pixelWidth: Math.round(width * scale),
          pixelHeight: Math.round(height * scale),
        }
      : null;
    const background = blurred => {
      const paint = state =>
        this.#paintBackground(context, width, height, state, blurred, layers);
      if (blend && from.mode === "hue" && target.mode === "hue") {
        this.#shown = {
          mode: "hue",
          hue: zenRust("portraitLerpHue", {
            from: from.hue,
            to: target.hue,
            progress,
          }),
        };
        paint(this.#shown);
        return;
      }
      if (blend) {
        paint(from);
        context.globalAlpha = progress;
      }
      paint(target);
      context.globalAlpha = 1;
      this.#shown = blend ? from : target;
    };
    const card = () => {
      context.beginPath();
      context.roundRect(cardX, cardY, cardWidth, cardHeight, radius);
    };
    context.save();
    context.scale(scale, scale);
    background(false);

    context.save();
    context.beginPath();
    context.roundRect(
      cardX - outline,
      cardY - outline,
      cardWidth + 2 * outline,
      cardHeight + 2 * outline,
      radius + outline
    );
    context.roundRect(cardX, cardY, cardWidth, cardHeight, radius);
    context.clip("evenodd");
    if (preview) {
      background(true);
    } else {
      const small = new this.#window.OffscreenCanvas(
        Math.ceil(width / EXPORT_BLUR_SHRINK),
        Math.ceil(height / EXPORT_BLUR_SHRINK)
      );
      const smallContext = small.getContext("2d");
      smallContext.scale(1 / EXPORT_BLUR_SHRINK, 1 / EXPORT_BLUR_SHRINK);
      smallContext.filter = `blur(${blurRadius / EXPORT_BLUR_SHRINK}px)`;
      this.#paintBackground(smallContext, width, height, target, false, null);
      context.drawImage(small, 0, 0, width, height);
    }
    context.fillStyle = "rgba(255, 255, 255, 0.18)";
    context.fillRect(0, 0, width, height);
    context.restore();

    context.save();
    context.shadowColor = "rgba(0, 0, 0, 0.35)";
    context.shadowBlur = cardY * 0.4 * scale;
    context.shadowOffsetY = cardY * 0.12 * scale;
    context.fillStyle = "rgb(255,255,255)";
    card();
    context.fill();
    context.restore();

    context.save();
    card();
    context.clip();
    context.drawImage(this.#snapshot, cardX, cardY, cardWidth, cardHeight);
    context.restore();
    context.restore();
  }

  #paintBackground(context, width, height, { mode, hue }, blurred, layers) {
    if (mode === "desktop" && this.#desktop) {
      if (layers) {
        const { pixelWidth, pixelHeight, blurRadius } = layers;
        context.drawImage(
          this.#desktopLayer(blurred, pixelWidth, pixelHeight, blurRadius),
          0,
          0,
          width,
          height
        );
      } else {
        this.#drawCover(context, this.#desktop, width, height);
      }
      return;
    }
    if (mode === "plain") {
      context.fillStyle = this.#window
        .getComputedStyle(this.panel)
        .getPropertyValue("--zen-browser-toolbar-capture-plain-background");
      context.fillRect(0, 0, width, height);
      return;
    }
    const pixelWidth = layers?.pixelWidth ?? width;
    const pixelHeight = layers?.pixelHeight ?? height;
    const bottom = new this.#window.OffscreenCanvas(pixelWidth, pixelHeight);
    const bottomContext = bottom.getContext("2d");
    bottomContext.fillStyle = rowGradient(
      bottomContext,
      hue,
      "bottom",
      pixelWidth
    );
    bottomContext.fillRect(0, 0, pixelWidth, pixelHeight);
    bottomContext.globalCompositeOperation = "destination-in";
    const fade = bottomContext.createLinearGradient(0, 0, 0, pixelHeight);
    fade.addColorStop(0, "rgba(0, 0, 0, 0)");
    fade.addColorStop(1, "rgb(0, 0, 0)");
    bottomContext.fillStyle = fade;
    bottomContext.fillRect(0, 0, pixelWidth, pixelHeight);
    context.fillStyle = rowGradient(context, hue, "top", width);
    context.fillRect(0, 0, width, height);
    context.drawImage(bottom, 0, 0, width, height);
  }

  async #render() {
    const { width, height } = this.#layout();
    const canvas = new this.#window.OffscreenCanvas(width, height);
    this.#paint(canvas.getContext("2d"), 1);
    return canvas.convertToBlob({ type: "image/png" });
  }

  async #copy() {
    const browser = this.#browser;
    const { panel } = this;
    if (!browser || panel.state === "closed") {
      return;
    }
    const hidden = new Promise(resolve =>
      panel.addEventListener("popuphidden", resolve, { once: true })
    );
    panel.hidePopup();
    await hidden;
    const windowGlobal = browser.browsingContext?.currentWindowGlobal;
    if (!windowGlobal || this.#snapshot) {
      return;
    }
    this.#snapshot = await windowGlobal.drawSnapshot(
      null,
      this.#window.devicePixelRatio,
      "rgb(255,255,255)"
    );
    const blob = await this.#render();
    this.#snapshot.close();
    this.#snapshot = null;
    await this.#putOnClipboard(await blob.arrayBuffer());
    this.#window.gZenUIManager.showToast(
      "zen-browser-toolbar-capture-copied-toast"
    );
  }

  /**
   * Like BrowserUtils.copyImageToClipboard, but decodes the image on the
   * decode pool instead of the main thread.
   *
   * @param {ArrayBuffer} buffer - PNG bytes.
   */
  async #putOnClipboard(buffer) {
    const stream = Cc[
      "@mozilla.org/io/arraybuffer-input-stream;1"
    ].createInstance(Ci.nsIArrayBufferInputStream);
    stream.setData(buffer, 0, buffer.byteLength);
    const imageTools = Cc["@mozilla.org/image/tools;1"].getService(
      Ci.imgITools
    );
    const image = await new Promise((resolve, reject) =>
      imageTools.decodeImageAsync(
        stream,
        "image/png",
        (decoded, status) =>
          Components.isSuccessCode(status)
            ? resolve(decoded)
            : reject(
                Components.Exception("Could not decode the capture", status)
              ),
        Services.tm.currentThread
      )
    );
    const transferable = Cc[
      "@mozilla.org/widget/transferable;1"
    ].createInstance(Ci.nsITransferable);
    transferable.init(null);
    transferable.addDataFlavor("application/x-moz-nativeimage");
    transferable.setTransferData("application/x-moz-nativeimage", image);
    Services.clipboard.setData(
      transferable,
      null,
      Services.clipboard.kGlobalClipboard
    );
  }
}
