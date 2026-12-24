// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

import { AppConstants } from "resource://gre/modules/AppConstants.sys.mjs";
import { XPCOMUtils } from "resource://gre/modules/XPCOMUtils.sys.mjs";
import { zenRust } from "resource:///modules/ZenRust.sys.mjs";

const lazy = {};

ChromeUtils.defineESModuleGetters(lazy, {
  JSONFile: "resource://gre/modules/JSONFile.sys.mjs",
  clearTimeout: "resource://gre/modules/Timer.sys.mjs",
  setTimeout: "resource://gre/modules/Timer.sys.mjs",
});

XPCOMUtils.defineLazyPreferenceGetter(
  lazy,
  "gBaseUrl",
  "zen.share.base-url",
  "",
  null,
  value => value.trim().replace(/\/+$/, "")
);

XPCOMUtils.defineLazyPreferenceGetter(
  lazy,
  "gSecretKey",
  "zen.share.secret-key",
  ""
);

const CACHE_FILE = "zen-share-cache.json";

// The server rejects bigger bodies at 25 MiB.
const MAX_SHARE_BYTES = 25 * 1024 * 1024;
const MAX_NAME_LENGTH = 200;

// Uploads can be tens of MiB, reads are small JSON.
const CREATE_TIMEOUT_MS = 120000;
const READ_TIMEOUT_MS = 30000;

export class ZenShareError extends Error {
  /**
   * @param {string} code - One of "invalid-document", "auth", "too-large",
   *      "rate-limited", "not-found", "network", "server".
   * @param {string} message
   */
  constructor(code, message) {
    super(message);
    this.name = "ZenShareError";
    this.code = code;
  }
}

class nsZenShareClient {
  #cacheFile = null;

  get #baseUrl() {
    return lazy.gBaseUrl;
  }

  #authHeaders() {
    // A secret key authorizes on its own and makes the share permanent. Never
    // send both keys.
    if (lazy.gSecretKey) {
      return { "x-secret-key": lazy.gSecretKey };
    }
    return { "x-api-key": AppConstants.MOZ_MOZILLA_API_KEY };
  }

  /**
   * Validates a share document against the schema.
   *
   * @param {object} doc
   * @returns {Promise<{valid: boolean, errors: object[]}>}
   */
  async validateDocument(doc) {
    return zenRust("shareValidateDoc", { doc: doc ?? null });
  }

  async #assertValidDocument(doc) {
    const result = await this.validateDocument(doc);
    if (!result.valid) {
      console.error("ZenShare: document fails the schema", result.errors);
      throw new ZenShareError(
        "invalid-document",
        "share document fails the schema"
      );
    }
  }

  async #request(url, options, timeoutMs = READ_TIMEOUT_MS) {
    const controller = new AbortController();
    const timer = lazy.setTimeout(() => controller.abort(), timeoutMs);
    let response;
    try {
      response = await fetch(url, {
        credentials: "omit",
        signal: controller.signal,
        ...options,
      });
    } catch (e) {
      throw new ZenShareError(
        "network",
        `could not reach ${url}: ${e.message}`
      );
    } finally {
      lazy.clearTimeout(timer);
    }
    if (response.ok) {
      return response;
    }
    let message = `${response.status}`;
    try {
      message = (await response.json()).error || message;
    } catch (e) {}
    throw new ZenShareError(
      zenRust("shareHttpErrorCode", { status: response.status }),
      message
    );
  }

  /**
   * Uploads a share document.
   *
   * @param {object} doc - A document conforming to share.schema.json.
   * @param {{name?: string}} options - Optional sharer display name, shown on
   *   the share page as "A Space from {name}".
   * @returns {Promise<object>} The create response, plus `link`: the absolute
   *   public page URL to hand to the user.
   */
  async createShare(doc, { name } = {}) {
    const base = this.#baseUrl;
    const headers = this.#authHeaders();
    await this.#assertValidDocument(doc);
    const body = JSON.stringify(doc);
    if (new TextEncoder().encode(body).length > MAX_SHARE_BYTES) {
      throw new ZenShareError("too-large", "share document is over 25 MiB");
    }
    let url = `${base}/api/shares`;
    if (name) {
      url += `?name=${encodeURIComponent(name.slice(0, MAX_NAME_LENGTH))}`;
    }
    const response = await this.#request(
      url,
      {
        method: "POST",
        headers: { ...headers, "content-type": "application/json" },
        body,
      },
      CREATE_TIMEOUT_MS
    );
    const created = await response.json();
    return { ...created, link: base + created.webUrl };
  }

  /**
   * Shares a document, reusing the link of an earlier identical share when
   * the server still has it.
   *
   * @param {object} doc - A document conforming to share.schema.json.
   * @param {{name?: string}} options - Optional sharer display name.
   * @returns {Promise<object>} As createShare, plus `reused`: whether an
   *   existing link was handed back.
   */
  async findOrCreateShare(doc, { name } = {}) {
    const hash = await this.hashDocument(doc, { name });
    const cache = await this.#cache();
    const cached = cache.data.shares[hash];
    if (
      cached?.link &&
      (!cached.expiresAt || Date.parse(cached.expiresAt) > Date.now())
    ) {
      try {
        await this.getShare(cached.id);
        return { ...cached, reused: true };
      } catch (e) {
        delete cache.data.shares[hash];
      }
    }
    const created = await this.createShare(doc, { name });
    const entry = {
      id: created.id ?? this.parseShareUrl(created.link)?.id,
      link: created.link,
      expiresAt: created.expiresAt ?? null,
      createdAt: Date.now(),
    };
    cache.data.shares[hash] = entry;
    this.#pruneCache(cache.data.shares);
    cache.saveSoon();
    return { ...created, ...entry, reused: false };
  }

  /**
   * @param {object} doc - A share document.
   * @param {{name?: string}} options - The sharer name, part of the identity.
   * @returns {Promise<string>} A SHA-256 hex digest of the document with its
   *   keys sorted, so the same content always hashes the same.
   */
  async hashDocument(doc, { name } = {}) {
    return zenRust("shareHashDoc", { doc: doc ?? null, name: name || "" });
  }

  async #cache() {
    if (!this.#cacheFile) {
      this.#cacheFile = new lazy.JSONFile({
        path: PathUtils.join(PathUtils.profileDir, CACHE_FILE),
      });
      await this.#cacheFile.load();
      this.#cacheFile.data.shares ??= {};
    }
    return this.#cacheFile;
  }

  // Drops expired links and keeps only the newest entries.
  #pruneCache(shares) {
    const entries = Object.entries(shares).map(([hash, entry]) => ({
      hash,
      entry: {
        id: entry.id ?? null,
        link: entry.link ?? null,
        expiresAt: entry.expiresAt ?? null,
        createdAt: entry.createdAt ?? 0,
      },
      expiresAtMs: entry.expiresAt ? Date.parse(entry.expiresAt) : null,
    }));
    const kept = zenRust("sharePruneCache", { entries, nowMs: Date.now() });
    for (const key of Object.keys(shares)) {
      delete shares[key];
    }
    for (const { hash, entry } of kept) {
      shares[hash] = entry;
    }
  }

  /**
   * Recognizes public share page URLs on the configured server.
   *
   * @param {string} spec
   * @returns {?{type: string, id: string}} null when the URL is not a share
   *   page (or no server is configured).
   */
  parseShareUrl(spec) {
    return typeof spec === "string"
      ? zenRust("shareParseUrl", { spec, baseUrl: this.#baseUrl })
      : null;
  }

  /**
   * Fetches everything needed to preview and import a share: the validated
   * document, plus the sharer's display name.
   *
   * @param {{id: string}} share - As returned by parseShareUrl.
   * @returns {Promise<{doc: object, name: ?string}>}
   */
  async fetchSharePreview(share) {
    const meta = await this.getShare(share.id);
    await this.#assertValidDocument(meta.data);
    return { doc: meta.data, name: meta.name || null };
  }

  /**
   * Fetches a share with its metadata (authed):
   * { id, name, createdAt, expiresAt, size, data }.
   *
   * @param {string} id
   */
  async getShare(id) {
    const response = await this.#request(`${this.#baseUrl}/api/shares/${id}`, {
      headers: this.#authHeaders(),
    });
    return response.json();
  }
}

export const ZenShareClient = new nsZenShareClient();
