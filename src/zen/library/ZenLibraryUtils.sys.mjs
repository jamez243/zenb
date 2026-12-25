/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

import { zenRust } from "resource:///modules/ZenRust.sys.mjs";

const lazy = {};

ChromeUtils.defineESModuleGetters(lazy, {
  Downloads: "resource://gre/modules/Downloads.sys.mjs",
  DownloadsCommon:
    "moz-src:///browser/components/downloads/DownloadsCommon.sys.mjs",
  DownloadUtils: "resource://gre/modules/DownloadUtils.sys.mjs",
});

ChromeUtils.defineLazyGetter(lazy, "mimeService", () =>
  Cc["@mozilla.org/mime;1"].getService(Ci.nsIMIMEService)
);

ChromeUtils.defineLazyGetter(
  lazy,
  "l10n",
  () =>
    new Localization(["browser/zen-library.ftl", "browser/downloads.ftl"], true)
);

ChromeUtils.defineLazyGetter(
  lazy,
  "numberFormat",
  () => new Services.intl.NumberFormat()
);

// The library shows a space by building copies of its real tabs and folders,
// which fire the same events the real ones do.
export const LIBRARY_COPY_ATTRIBUTE = "zen-library-copy";

/**
 * Every copy is marked as it is made, tabs and folders alike, and what has to
 * be held back are the events a tab or a folder raises about itself, so the
 * element in hand is the whole answer.
 *
 * @param {EventTarget} target - What an event happened to
 * @returns {boolean} Whether it is one of the library's copies, connected or
 *   already thrown away
 */
export function isLibraryCopy(target) {
  return !!target?.hasAttribute?.(LIBRARY_COPY_ATTRIBUTE);
}

/** The groups a file can be filtered by, in the order they are offered. */
export const FILE_GROUPS = [
  "images",
  "video",
  "audio",
  "documents",
  "archives",
  "apps",
];

/**
 * The extensions the Media scan bothers to carry back out of a folder. What
 * a file holds is still decided by its content type (see {@link mediaKindOf})
 */
export const MEDIA_EXTENSIONS = [
  // Pictures
  ...`jpg jpeg jpe png gif webp avif bmp ico icns svg
      heic heif jxl tif tiff cr2 cr3 nef arw dng raf orf rw2`.split(/\s+/),
  // Video
  ...`mp4 m4v mov webm mkv avi wmv flv mpg mpeg mpe
      3gp 3g2 ogv mts m2ts`.split(/\s+/),
];

/**
 * @param {string} fileName - A file's name, with or without its path
 * @returns {string} Its extension, lowercased, or "" when it has none
 */
export function extensionOf(fileName) {
  return zenRust("libraryExtensionOf", {
    fileName: typeof fileName === "string" ? fileName : null,
  });
}

const TYPE_BY_EXTENSION = new Map();

/**
 * @param {string} fileName - A file's name
 * @returns {string} What the browser believes the file holds, or "" when it
 *   has no idea
 */
export function contentTypeOf(fileName) {
  const extension = extensionOf(fileName);
  if (!extension) {
    return "";
  }
  let type = TYPE_BY_EXTENSION.get(extension);
  if (type === undefined) {
    try {
      type = lazy.mimeService.getTypeFromExtension(extension);
    } catch {
      type = "";
    }
    TYPE_BY_EXTENSION.set(extension, type);
  }
  return type;
}

/**
 * @param {string} fileName - A file's name
 * @returns {string|null} "image", "video" or "audio", or null for anything
 *   that is none of those
 */
export function mediaKindOf(fileName) {
  return zenRust("libraryMediaKindOf", {
    contentType: contentTypeOf(fileName),
    extension: extensionOf(fileName),
  });
}

/**
 * @param {string} fileName - A file's name
 * @returns {string|null} The group it belongs to, of {@link FILE_GROUPS}
 */
export function fileGroupOf(fileName) {
  return zenRust("libraryFileGroupOf", {
    contentType: contentTypeOf(fileName),
    extension: extensionOf(fileName),
  });
}

/**
 * @param {string} fileName - A file's name
 * @returns {boolean} Whether the file itself can stand in for its icon
 */
export function canDrawThumbnail(fileName) {
  return zenRust("libraryCanDrawThumbnail", {
    contentType: contentTypeOf(fileName),
  });
}

/**
 * Why a download was stopped before it landed.
 *
 * @param {object} download - A download blocked by the reputation check
 * @returns {string} What to say about it
 */
export function blockedText(download) {
  return downloadString(
    zenRust("libraryBlockedL10nId", {
      verdict: download.error?.reputationCheckVerdict ?? null,
      uncommon: lazy.Downloads.Error.BLOCK_VERDICT_UNCOMMON,
      insecure: lazy.Downloads.Error.BLOCK_VERDICT_INSECURE,
      unwanted: lazy.Downloads.Error.BLOCK_VERDICT_POTENTIALLY_UNWANTED,
    })
  );
}

/**
 * Reads one of Firefox's own download strings.
 *
 * @param {string} id - A message id from browser/downloads.ftl.
 * @param {object} [args] - Its arguments, if it takes any.
 * @returns {string} The translated text.
 */
export function downloadString(id, args) {
  return lazy.l10n.formatValueSync(id, args);
}

/**
 * Joins the parts of a download's status the way Firefox writes them.
 *
 * @param {...string} parts - The parts, of which empty ones are dropped.
 * @returns {string} The joined status.
 */
export function joinDownloadStatus(...parts) {
  return parts
    .filter(Boolean)
    .reduce((start, end) =>
      downloadString("downloads-status-separator", { start, end })
    );
}

/**
 * @param {object} download - Any download
 * @returns {boolean} Whether the reputation check stopped it
 */
export function isBlocked(download) {
  return !!download.error?.becauseBlockedByReputationCheck;
}

/**
 * @param {object} download - Any download
 * @returns {boolean} Whether there is anything to try again
 */
export function canRetry(download) {
  return zenRust("libraryCanRetryDownload", {
    stopped: !!download.stopped,
    succeeded: !!download.succeeded,
    blocked: isBlocked(download),
    canceled: !!download.canceled,
    hasError: !!download.error,
  });
}

/**
 * Picks a download back up (see gh-15928).
 *
 * @param {object} download - A download that stopped before it was done
 * @param {Window} window - The window to download into, for the rare entry
 *   that has no download left to pick up
 */
export function retryDownload(download, window) {
  if (download.start) {
    // Errors when retrying are already reported as download failures.
    download.start().catch(() => {});
    return;
  }
  const targetName = download.target.path
    ? PathUtils.filename(download.target.path)
    : null;
  window.DownloadURL(download.source.url, targetName, window.document);
}

/**
 * Asks whether a download the reputation check stopped should be kept after
 * all, the way the downloads panel does, and does what the answer says.
 *
 * @param {object} download - A download blocked by the reputation check
 * @param {Window} window - The window to ask in
 * @param {Function} [openDownload] - Called with the download once it is
 *   unblocked, when the answer is to open it
 * @returns {Promise<void>}
 */
export function confirmUnblock(download, window, openDownload) {
  return lazy.DownloadsCommon.confirmUnblockDownload({
    verdict: download.error.reputationCheckVerdict,
    becauseBlockedByReputationCheck: true,
    window,
    dialogType: "chooseUnblock",
  })
    .then(answer => {
      switch (answer) {
        case "open":
          return download.unblock().then(() => openDownload?.(download));
        case "unblock":
          return download.unblock();
        case "confirmBlock":
          return download.confirmBlock();
        default:
          return undefined;
      }
    })
    .catch(console.error);
}

// What a download has to say for itself

/**
 * What each download's last text settled on as its time left, so that the
 * countdown moves the way it does in the downloads panel rather than with
 * every swing of the transfer rate.
 */
const lastSeconds = new WeakMap();

/**
 * @param {object} download - A download that is still coming in
 * @returns {string} What is left of it, as "1m 14s", or nothing at all while
 *   its speed gives no answer
 */
function timeLeftText(download) {
  const seconds =
    download.hasProgress && download.speed > 0
      ? (download.totalBytes - download.currentBytes) / download.speed
      : -1;
  if (seconds < 0) {
    return "";
  }
  // Only for the smoothing it does; the text it makes is the long form.
  const [, smoothed] = lazy.DownloadUtils.getTimeLeft(
    seconds,
    lastSeconds.get(download) ?? Infinity
  );
  lastSeconds.set(download, smoothed);
  const [time, unit, subTime, subUnit] =
    lazy.DownloadUtils.convertTimeUnits(smoothed);
  const format = value => lazy.numberFormat.format(value);
  return subTime > 0
    ? `${format(time)}${unit} ${format(subTime)}${subUnit}`
    : `${format(time)}${unit}`;
}

/**
 * @param {object} download - A download that is still coming in
 * @returns {string} How fast it is coming in, as "3.2 MB/s", or nothing at
 *   all while it has no speed to go by
 */
function speedText(download) {
  if (download.stopped || !(download.speed > 0)) {
    return "";
  }
  const [rate, unit] = lazy.DownloadUtils.convertByteUnits(download.speed);
  return lazy.l10n.formatValueSync("library-downloads-speed", { rate, unit });
}

/**
 * @param {object} download - A download that is still coming in
 * @param {object} [options]
 * @param {boolean} [options.speed] - Whether to say how fast it is coming in
 * @returns {string} How much of it is here, how fast it comes in and how long
 *   is left of it, as "156 MB/1.07 GB · 3.2 MB/s · 1m 14s"
 */
export function transferText(download, { speed = false } = {}) {
  const [current, currentUnit] = lazy.DownloadUtils.convertByteUnits(
    download.currentBytes
  );
  const rate = speed ? speedText(download) : "";
  if (!download.hasProgress) {
    return zenRust("libraryFormatTransferText", {
      current: String(current),
      currentUnit: String(currentUnit),
      hasProgress: false,
      rate,
      timeLeft: "",
    });
  }
  const [total, totalUnit] = lazy.DownloadUtils.convertByteUnits(
    download.totalBytes
  );
  return zenRust("libraryFormatTransferText", {
    current: String(current),
    currentUnit: String(currentUnit),
    totalValue: String(total),
    totalUnit: String(totalUnit),
    hasProgress: true,
    rate,
    timeLeft: timeLeftText(download),
  });
}
