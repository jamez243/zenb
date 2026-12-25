// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

// Exercise the real Gecko adapters against the release WebAssembly artifact.
// This harness supplies only the platform imports used by the pure tests.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { registerHooks } from "node:module";
import { test } from "node:test";
import { createContext, runInContext } from "node:vm";
import { binary } from "../src/zen/common/sys/ZenRustBinary.sys.mjs";
import { zenRust } from "../src/zen/common/sys/ZenRust.sys.mjs";

const read = path => readFileSync(new URL(path, import.meta.url), "utf8");
const jsonFiles = new Map();
class JSONFile {
  constructor(options) {
    this.path = options.path;
    this.dataPostProcessor = options.dataPostProcessor ?? (data => data);
    this.data = this.dataPostProcessor({});
  }
  async load() {
    const raw = jsonFiles.has(this.path)
      ? JSON.parse(jsonFiles.get(this.path))
      : {};
    this.data = this.dataPostProcessor(raw);
    this.dataReady = true;
  }
  saveSoon() {
    jsonFiles.set(this.path, JSON.stringify(this.data));
  }
  async finalize() {
    this.saveSoon();
  }
}
const installedEngines = [];
const modules = new Map([
  ["resource:///modules/ZenRustBinary.sys.mjs", { binary }],
  ["resource://gre/modules/JSONFile.sys.mjs", { JSONFile }],
  [
    "moz-src:///toolkit/components/search/SearchService.sys.mjs",
    { SearchService: { getVisibleEngines: async () => installedEngines } },
  ],
]);
globalThis.ChromeUtils = {
  defineESModuleGetters(target, getters) {
    for (const [name, url] of Object.entries(getters)) {
      Object.defineProperty(target, name, {
        configurable: true,
        get() {
          const value = modules.get(url)?.[name];
          assert.ok(
            value !== undefined,
            `missing stub export ${name} from ${url}`
          );
          return value;
        },
      });
    }
  },
  defineLazyGetter(target, name, fn) {
    Object.defineProperty(target, name, {
      configurable: true,
      get() {
        const value = fn();
        Object.defineProperty(target, name, { value, configurable: true });
        return value;
      },
    });
  },
  generateQI: () => () => ({}),
  importESModule(name) {
    assert.ok(modules.has(name), name);
    return modules.get(name);
  },
};
globalThis.PathUtils = {
  profileDir: ".",
  tempDir: "/tmp",
  join: (...parts) => parts.join("/"),
};
globalThis.IOUtils = {
  async remove(path) {
    jsonFiles.delete(path);
  },
  async exists() {
    return false;
  },
  async makeDirectory() {},
  async readUTF8() {
    return "";
  },
};
globalThis.AppConstants = { platform: "linux", MOZ_MOZILLA_API_KEY: "test" };
globalThis.window = {
  addEventListener() {},
  matchMedia: query => ({ matches: query.includes("linux") }),
};
globalThis.document = {
  getElementById(id) {
    if (id === "PanelUI-zen-gradient-generator-opacity") {
      return { min: "0", max: "1" };
    }
    return null;
  },
};
globalThis.gZenWorkspaces = {
  shouldHaveWorkspaces: false,
  privateWindowOrDisabled: true,
};
globalThis.PrivateBrowsingUtils = {
  isWindowPrivate: () => false,
};

class PropertyBag extends Map {
  setPropertyAsBool(key, value) {
    this.set(key, value);
  }
  getPropertyAsBool(key) {
    return this.get(key);
  }
  hasKey(key) {
    return this.has(key);
  }
}
globalThis.Ci = {
  nsIPropertyBag2: PropertyBag,
  nsIWritablePropertyBag2: PropertyBag,
  nsIZenBoostsBackend: {},
};
const sharedPrefs = new Map();
globalThis.Services = {
  appinfo: { inSafeMode: false },
  wm: {
    getMostRecentWindow: () => window,
    getEnumerator: () => [],
  },
  tm: { dispatchToMainThread: setImmediate },
  obs: { addObserver() {}, removeObserver() {}, notifyObservers() {} },
  prefs: {
    prefHasUserValue: key => sharedPrefs.has(key),
    getBoolPref: (key, fallback = false) => sharedPrefs.get(key) ?? fallback,
    getStringPref: (key, fallback = "") => sharedPrefs.get(key) ?? fallback,
    setStringPref: (key, value) => sharedPrefs.set(key, value),
    clearUserPref: key => sharedPrefs.delete(key),
    addObserver() {},
    removeObserver() {},
  },
};
globalThis.XPCOMUtils = {
  declareLazy() {
    return {
      backend: {
        removeAllBoosts() {},
        setBoostForDomain() {},
        removeBoostForDomain() {},
        setWorkspaceAccent() {},
      },
    };
  },
  defineLazyPreferenceGetter(
    target,
    name,
    pref,
    fallback,
    _onChange,
    transform
  ) {
    Object.defineProperty(target, name, {
      configurable: true,
      get() {
        const raw = sharedPrefs.has(pref) ? sharedPrefs.get(pref) : fallback;
        return transform ? transform(raw) : raw;
      },
    });
  },
};

globalThis.Localization = class Localization {
  constructor() {}
  async formatValues(keys) {
    return keys.map(k => (typeof k === "string" ? k : k.id));
  }
};
const stubs = new Map([
  [
    "resource://gre/modules/JSONFile.sys.mjs",
    `export const JSONFile = globalThis.ChromeUtils.importESModule("resource://gre/modules/JSONFile.sys.mjs").JSONFile;`,
  ],
  [
    "resource://gre/modules/AppConstants.sys.mjs",
    `export const AppConstants = globalThis.AppConstants;`,
  ],
  [
    "resource://gre/modules/XPCOMUtils.sys.mjs",
    `export const XPCOMUtils = globalThis.XPCOMUtils;`,
  ],
  [
    "moz-src:///browser/components/urlbar/UrlbarUtils.sys.mjs",
    `export class UrlbarProvider {}`,
  ],
  [
    "chrome://browser/content/urlbar/UrlbarShared.mjs",
    `export const UrlbarShared = { RESULT_SOURCE: {}, RESULT_TYPE: {}, HIGHLIGHT: {}, PROVIDER_TYPE: {}, MAX_TEXT_LENGTH: 4096 };`,
  ],
  [
    "resource:///modules/ZenUBGlobalActions.sys.mjs",
    `export const globalActions = []; export const labelFor = () => "";`,
  ],
  [
    "resource:///modules/zen/ZenLiveFolder.sys.mjs",
    `export class nsZenLiveFolderProvider {
      constructor({ id, state, manager }) { this.id = id; this.state = { ...state }; this.manager = manager; }
      async fetch() { throw new Error("stub fetch"); }
      refresh() { this._refreshed = (this._refreshed ?? 0) + 1; }
      requestSave() { this._saved = (this._saved ?? 0) + 1; }
      onOptionTrigger() {}
      onActionButtonClick() {}
    }`,
  ],
  [
    "chrome://browser/content/zen-components/ZenCommonUtils.mjs",
    `export class nsZenDOMOperatedFeature {}
     export class nsZenMultiWindowFeature {}
     export class nsZenPreloadedFeature {}`,
  ],
]);
registerHooks({
  resolve(name, context, next) {
    if (name === "resource:///modules/ZenRust.sys.mjs") {
      return next(
        new URL("../src/zen/common/sys/ZenRust.sys.mjs", import.meta.url).href,
        context
      );
    }
    if (name === "resource:///modules/zen/ZenGradientGenerator.mjs") {
      return next(
        new URL("../src/zen/spaces/ZenGradientGenerator.mjs", import.meta.url)
          .href,
        context
      );
    }
    if (stubs.has(name)) {
      return {
        url: "data:text/javascript," + encodeURIComponent(stubs.get(name)),
        shortCircuit: true,
      };
    }
    return next(name, context);
  },
});

const manager =
  await import("../src/zen/space-routing/ZenSpaceRoutingManager.sys.mjs");
modules.set(
  "resource:///modules/zen/spacerouting/ZenSpaceRoutingManager.sys.mjs",
  manager
);
const learnerModule =
  await import("../src/zen/urlbar/ZenUBResultsLearner.sys.mjs");
modules.set("resource:///modules/ZenUBResultsLearner.sys.mjs", learnerModule);
const { ZenSiteSearch } =
  await import("../src/zen/urlbar/ZenSiteSearch.sys.mjs");
const { ZenKeyboardShortcuts } =
  await import("../src/zen/kbs/ZenKeyboardShortcuts.sys.mjs");
const { nsZenThemePicker } =
  await import("../src/zen/spaces/ZenGradientGenerator.mjs");
const shareClientModule =
  await import("../src/zen/share/ZenShareClient.sys.mjs");
modules.set(
  "resource:///modules/zen/share/ZenShareClient.sys.mjs",
  shareClientModule
);
const boostsManagerModule =
  await import("../src/zen/boosts/ZenBoostsManager.sys.mjs");
modules.set(
  "resource:///modules/zen/boosts/ZenBoostsManager.sys.mjs",
  boostsManagerModule
);
const { syncableIconUrl, canonicalJSON, recordDigest, ZenSpacesSyncModel } =
  await import("../src/zen/sync/ZenSpacesSyncModel.sys.mjs");
const { scoreActionMatch } =
  await import("../src/zen/urlbar/ZenUBActionsProvider.sys.mjs");
await import("../src/zen/split-view/ZenViewSplitter.mjs");
await import("../src/zen/mods/ZenMods.mjs");
await import("../src/zen/share/ZenShareManager.mjs");
const { nsRssLiveFolderProvider } =
  await import("../src/zen/live-folders/providers/RssLiveFolder.sys.mjs");
const { nsGithubLiveFolderProvider } =
  await import("../src/zen/live-folders/providers/GithubLiveFolder.sys.mjs");
const { default: checkForUpdates } =
  await import("../src/zen/common/modules/ZenUpdates.mjs");

test("first-match routing matches upstream fixtures, lookbehind regex, and lone surrogates", () => {
  const cases = JSON.parse(read("../rust/zen-routing/tests/fixtures.json"));
  assert.ok(cases.length > 0);
  for (const { uri, fromExternal, expected, ...table } of cases) {
    assert.equal(zenRust("route", { uri, fromExternal, table }), expected);
  }
  // A lookbehind exercises the Gecko regex host import.
  assert.ok(
    zenRust("matches", {
      uri: "https://zen.app",
      route: { matchType: "regex", reference: "(?<=//)ZEN" },
    })
  );
  // Lone UTF-16 surrogates must be normalized before crossing into Rust UTF-8.
  assert.equal(
    zenRust("matches", {
      uri: "https://zen.app/\uD800",
      route: { matchType: "contains", reference: "zen.app" },
    }),
    true
  );
});

// Two tasks in these files explicitly create real Firefox tabs or containers.
// They require mach and must stay visible in the Node runner's skip count.
const browserOnly = new Set([
  "test_onAfterAddTab_activates_workspace_on_origin",
  "test_route_container_reaches_a_real_tab",
]);

// Run the unmodified routing test files with their shared head.js.
for (const name of [
  "route_matching",
  "route_uri",
  "crud",
  "redirect_navigation",
  "container",
  "on_add_tab",
  "fuzz",
]) {
  test("routing / " + name, async t => {
    const tasks = [];
    const setups = [];
    const cleanup = [];
    const context = createContext({
      ChromeUtils,
      Services,
      Ci,
      Cc: {
        "@mozilla.org/hash-property-bag;1": {
          createInstance: () => new PropertyBag(),
        },
      },
      TestUtils: {
        async waitForCondition(predicate, message) {
          for (let i = 0; i < 100; i++) {
            if (predicate()) return;
            await new Promise(resolve => setImmediate(resolve));
          }
          assert.fail(message);
        },
      },
      add_setup: fn => setups.push(fn),
      add_task: fn => tasks.push(fn),
      registerCleanupFunction: fn => cleanup.push(fn),
      info: message => t.diagnostic(message),
      ok: assert.ok,
      is: assert.strictEqual,
      // Arrays created in the VM have a different prototype.
      Assert: {
        ...assert,
        deepEqual: (a, b, msg) =>
          assert.deepEqual(structuredClone(a), structuredClone(b), msg),
      },
    });
    for (const file of ["head.js", "browser_space_routing_" + name + ".js"]) {
      runInContext(read("../src/zen/tests/space_routing/" + file), context, {
        filename: file,
      });
    }
    assert.ok(tasks.length > 0);
    try {
      for (const setup of setups) {
        await setup();
      }
      for (const task of tasks) {
        await t.test(
          task.name,
          { skip: browserOnly.has(task.name) && "requires Gecko" },
          task
        );
      }
    } finally {
      for (const fn of cleanup.reverse()) {
        await fn();
      }
    }
  });
}

test("split views round-trip DOM handles, grid placement, resize, and move", () => {
  const tabs = [{}, {}, {}];
  const root = window.gZenViewSplitter.calculateLayoutTree(tabs, "grid");
  assert.equal(root.direction, "row");
  assert.equal(root.children[0].children[1].tab, tabs[1]);
  assert.equal(root.children[0].parent, root);
  assert.equal(root.children[1].tab, tabs[2]);
  const tree = zenRust("split", { tabs: ["a", "b", "c"], gridType: "grid" });
  const { panes } = zenRust("arrange", { tree });
  assert.deepEqual(panes[1].inset, { top: 50, left: 0, right: 50, bottom: 0 });
  const resized = zenRust("resize", {
    tree,
    path: [],
    index: 0,
    movement: 65,
    minimum: 10,
  });
  assert.equal(resized.children[1].sizeInParent, 10);
  const moved = zenRust("move", {
    tree,
    tab: "b",
    target: "c",
    side: "center",
  });
  assert.equal(moved.children[1].tabId, "b");
  assert.throws(() => zenRust("split", { tabs: ["a"], gridType: "grid" }));
});

test("update notification runs once per version and respects opt-out and testingEnabled", () => {
  const notifications = [];
  const settings = zenRust("updateSettings");
  const prefs = new Map();
  globalThis.gZenUIManager = { testingEnabled: false };
  globalThis.Services = {
    ...globalThis.Services,
    appinfo: { version: "1" },
    urlFormatter: { formatURL: url => url },
    prefs: {
      getStringPref: (key, fallback) => prefs.get(key) ?? fallback,
      setStringPref: (key, value) => prefs.set(key, value),
      getBoolPref: (key, fallback) => prefs.get(key) ?? fallback,
    },
  };
  modules.set(
    "chrome://browser/content/zen-components/ZenSidebarNotification.mjs",
    { default: data => notifications.push(data) }
  );
  checkForUpdates();
  checkForUpdates();
  assert.equal(notifications.length, 1);
  assert.equal(notifications[0].autoHideMs, settings.timeout);
  prefs.set(settings.enabled, false);
  Services.appinfo.version = "2";
  checkForUpdates();
  assert.equal(prefs.get(settings.lastVersion), "2");
  assert.equal(notifications.length, 1);
  prefs.set(settings.enabled, true);
  globalThis.gZenUIManager.testingEnabled = true;
  Services.appinfo.version = "3";
  checkForUpdates();
  assert.equal(prefs.get(settings.lastVersion), "3");
  assert.equal(notifications.length, 1);
});

test("Boosts keeps transparent pixels intact, respects zero contrast, tints, and lifts dark inversions", () => {
  assert.equal(
    zenRust("boost", {
      original: 0x00123456,
      accent: 0xff0000ff,
      rotation: 30,
      invert: true,
      floor: 15,
    }),
    0x00123456
  );
  const gray = 0xff808080;
  const nearIdentity = zenRust("boost", {
    original: gray,
    accent: 0x003232c8,
    rotation: 180,
    invert: false,
    floor: 15,
  });
  for (const shift of [0, 8, 16]) {
    assert.ok(
      Math.abs(((nearIdentity >> shift) & 0xff) - ((gray >> shift) & 0xff)) <= 1
    );
  }
  const tinted = zenRust("boost", {
    original: gray,
    accent: 0xfff08214,
    rotation: 30,
    invert: false,
    floor: 15,
  });
  assert.notEqual(tinted, gray);
  assert.equal((tinted >>> 24) & 0xff, 0xff);
  assert.equal(
    zenRust("boost", {
      original: 0xffffffff,
      accent: 0,
      rotation: 0,
      invert: true,
      floor: 15,
    }) >>> 0,
    0xff0f0f0f
  );
});

const learnerBrowserOnly = new Set([
  "test_habitual_command_takes_the_first_slot",
]);

test("urlbar / browser_commands_learner", async t => {
  const prevPrefs = globalThis.Services.prefs;
  globalThis.Services.prefs = {
    prefHasUserValue: key => sharedPrefs.has(key),
    getBoolPref: (key, fallback = false) => sharedPrefs.get(key) ?? fallback,
    getStringPref: (key, fallback = "") => sharedPrefs.get(key) ?? fallback,
    setStringPref: (key, value) => sharedPrefs.set(key, value),
    clearUserPref: key => sharedPrefs.delete(key),
    addObserver() {},
    removeObserver() {},
  };
  const tasks = [];
  const cleanup = [];
  const context = createContext({
    ChromeUtils,
    PathUtils,
    IOUtils,
    add_task: fn => tasks.push(fn),
    registerCleanupFunction: fn => cleanup.push(fn),
    Assert: {
      ...assert,
      greater: (a, b, msg) => assert.ok(a > b, msg ?? `${a} <= ${b}`),
    },
  });
  runInContext(
    read("../src/zen/tests/urlbar/browser_commands_learner.js"),
    context,
    { filename: "browser_commands_learner.js" }
  );
  assert.ok(tasks.length > 0);
  try {
    for (const task of tasks) {
      await t.test(
        task.name,
        { skip: learnerBrowserOnly.has(task.name) && "requires Gecko" },
        task
      );
    }
  } finally {
    for (const fn of cleanup.reverse()) {
      await fn();
    }
    globalThis.Services.prefs = prevPrefs;
  }
});

test("site search resolves generated dump entries, matches keywords, and formats URLs", () => {
  const youtube = ZenSiteSearch.getById("youtube");
  assert.ok(youtube);
  assert.equal(youtube.id, "youtube");
  assert.equal(ZenSiteSearch.match("yt", "")?.id, "youtube");
  assert.equal(
    ZenSiteSearch.urlFor(youtube, "cute cats & dogs"),
    youtube.searchUrl.replace("{searchTerms}", "cute%20cats%20%26%20dogs")
  );
  assert.equal(
    ZenSiteSearch.urlFor(youtube, ""),
    new URL(youtube.searchUrl).origin + "/"
  );
});

test("keyboard shortcuts delegate modifier normalization, equality, and conflict defaults", () => {
  const defaults = zenRust("kbsDefaultConflicts");
  assert.ok(Array.isArray(defaults) && defaults.length > 0);
  const [zenId, zenDefault] = defaults.find(([, val]) => val === "zen");
  const [siteId, siteDefault] = defaults.find(([, val]) => val === "website");
  assert.equal(ZenKeyboardShortcuts.getDefaultConflict(zenId), zenDefault);
  assert.equal(ZenKeyboardShortcuts.getDefaultConflict(siteId), siteDefault);
  assert.equal(
    ZenKeyboardShortcuts.getDefaultConflict("zen-nonexistent-shortcut"),
    "ask"
  );
  const a = zenRust("kbsBindingFrom", {
    names: ["accel", "shift"],
    key: "K",
    keycode: null,
    platform: "macosx",
  });
  const b = zenRust("kbsBindingFrom", {
    names: ["shift", "meta"],
    key: "k",
    keycode: null,
    platform: "macosx",
  });
  assert.equal(zenRust("kbsSameBinding", { a, b, platform: "macosx" }), true);
});

test("gradient generator delegates empty Linux transparency, 3-color 64-strip overlays, and text styles", () => {
  const prevPrefs = globalThis.Services.prefs;
  globalThis.Services.prefs = {
    prefHasUserValue: key => sharedPrefs.has(key),
    getBoolPref: (key, fallback = false) => sharedPrefs.get(key) ?? fallback,
    getStringPref: (key, fallback = "") => sharedPrefs.get(key) ?? fallback,
    setStringPref: (key, value) => sharedPrefs.set(key, value),
    clearUserPref: key => sharedPrefs.delete(key),
    addObserver() {},
    removeObserver() {},
  };
  try {
    const picker = new nsZenThemePicker();
    picker.windowSchemeType = 1; // light
    picker.darkModeBias = "0.5";
    assert.equal(picker.getGradient([]), "rgba(255, 255, 255, 0.4)");
    const overlay = picker.getGradient([
      { c: [255, 0, 0], isCustom: false, isPrimary: true },
      { c: [0, 255, 0], isCustom: false, isPrimary: false },
      { c: [0, 0, 255], isCustom: false, isPrimary: false },
    ]);
    assert.equal((overlay.match(/no-repeat/g) ?? []).length, 65);
    assert.equal(typeof picker.shouldBeDarkMode([10, 10, 10]), "boolean");
    assert.equal(picker.shouldBeDarkMode([10, 10, 10]), true);
    assert.equal(picker.shouldBeDarkMode([250, 250, 250]), false);
    const styles = picker.toolbarTextStyles([100, 150, 200], true);
    assert.ok(styles["--toolbox-textcolor"].startsWith("rgba("));
    assert.ok(styles["--zen-theme-shaded-dark"].startsWith("rgb("));
    assert.ok(
      picker.getAccentColorForUI([120, 120, 120], false) ===
        "rgb(120, 120, 120)"
    );
  } finally {
    globalThis.Services.prefs = prevPrefs;
  }
});

const shareBrowserOnly = new Set(["test_SplitLinkNeverLoadsADangerousScheme"]);

for (const { name, skipSetup = false } of [
  { name: "url_parsing" },
  { name: "boost_document" },
  { name: "scheme_guard", skipSetup: true },
]) {
  test("share / browser_share_" + name, async t => {
    const prevBase = sharedPrefs.get("zen.share.base-url");
    sharedPrefs.set("zen.share.base-url", "https://example.com");
    const tasks = [];
    const setups = [];
    const cleanup = [];
    const context = createContext({
      ChromeUtils,
      structuredClone,
      add_setup: fn => setups.push(fn),
      add_task: fn => tasks.push(fn),
      registerCleanupFunction: fn => cleanup.push(fn),
      Assert: {
        ...assert,
        deepEqual: (a, b, msg) =>
          assert.deepEqual(structuredClone(a), structuredClone(b), msg),
      },
    });
    for (const file of ["head.js", "browser_share_" + name + ".js"]) {
      runInContext(read("../src/zen/tests/share/" + file), context, {
        filename: file,
      });
    }
    assert.ok(tasks.length > 0);
    try {
      if (!skipSetup) {
        for (const setup of setups) {
          await setup();
        }
      }
      for (const task of tasks) {
        await t.test(
          task.name,
          { skip: shareBrowserOnly.has(task.name) && "requires Gecko" },
          task
        );
      }
    } finally {
      for (const fn of cleanup.reverse()) {
        await fn();
      }
      if (prevBase === undefined) {
        sharedPrefs.delete("zen.share.base-url");
      } else {
        sharedPrefs.set("zen.share.base-url", prevBase);
      }
    }
  });
}

test("boosts selector safety, export filename sanitization, and share hashing/cache/errors", async () => {
  const { gZenBoostsManager } = boostsManagerModule;
  const { ZenShareClient } = shareClientModule;
  for (const selector of [
    "div.a > span:nth-child(2)",
    'a[href="{x}"]',
    "#a\\{b",
    ".md\\:flex:not(.b, [c='d;e'])",
  ]) {
    assert.ok(gZenBoostsManager.isSafeSelector(selector), selector);
  }
  for (const selector of [
    "",
    " ",
    "a{",
    "a}",
    "a;b",
    "a\\",
    "a\nb",
    "(a",
    "a /* b",
    "@media all",
  ]) {
    assert.ok(!gZenBoostsManager.isSafeSelector(selector), selector);
  }
  assert.equal(
    zenRust("boostSanitizeFilename", { name: "CON.json" }),
    "New Boost"
  );
  assert.equal(
    zenRust("boostSanitizeFilename", { name: "My/Boost:Name?" }),
    "MyBoostName"
  );

  const doc = { shared: { type: "space", name: "Demo", items: [] }, z: 1 };
  const expectedHex = createHash("sha256")
    .update(
      '{"name":"Alice","shared":{"items":[],"name":"Demo","type":"space"},"z":1}'
    )
    .digest("hex");
  assert.equal(
    await ZenShareClient.hashDocument(doc, { name: "Alice" }),
    expectedHex
  );
  assert.equal(zenRust("shareHttpErrorCode", { status: 403 }), "auth");
  assert.equal(zenRust("shareHttpErrorCode", { status: 404 }), "not-found");
  assert.equal(zenRust("shareHttpErrorCode", { status: 413 }), "too-large");
  assert.equal(zenRust("shareHttpErrorCode", { status: 429 }), "rate-limited");
  assert.equal(
    zenRust("shareHttpErrorCode", { status: 422 }),
    "invalid-document"
  );
  assert.equal(zenRust("shareHttpErrorCode", { status: 502 }), "server");

  const pruned = zenRust("sharePruneCache", {
    entries: [
      {
        hash: "old",
        entry: {
          id: "1",
          link: "https://example.com/space/1",
          expiresAt: "2020-01-01T00:00:00Z",
          createdAt: 100,
        },
        expiresAtMs: Date.parse("2020-01-01T00:00:00Z"),
      },
      {
        hash: "keep",
        entry: {
          id: "2",
          link: "https://example.com/space/2",
          expiresAt: null,
          createdAt: 50,
        },
        expiresAtMs: null,
      },
    ],
    nowMs: Date.parse("2026-01-01T00:00:00Z"),
  });
  assert.deepEqual(
    pruned.map(item => item.hash),
    ["keep"]
  );
});

test("spaces sync icon normalization, canonical JSON, SHA-256 base64 digest, and diff", () => {
  assert.equal(
    syncableIconUrl(
      "moz-remote-image:1?url=data%3Aimage%2Fsvg%2Bxml%3Butf8%2C%3Csvg%2F%3E&pid=4"
    ),
    "data:image/svg+xml;utf8,<svg/>"
  );
  assert.equal(syncableIconUrl("https://evil.example/icon.png"), "");
  assert.equal(
    syncableIconUrl("chrome://browser/skin/zen.svg"),
    "chrome://browser/skin/zen.svg"
  );

  const canonical = canonicalJSON({
    b: 1,
    10: 2,
    2: 3,
    a: undefined,
  });
  assert.equal(canonical, '{"2":3,"10":2,"a":null,"b":1}');

  const data = { url: "https://example.com", title: "Ex", icon: "" };
  const expectedB64 = createHash("sha256")
    .update(canonicalJSON({ kind: "tab", data }))
    .digest("base64");
  assert.equal(recordDigest("tab", data), expectedB64);

  const diff = zenRust("syncDiff", {
    uploaded: { keep: "d1", mod: "old", del: "d2", held: "d3" },
    current: { keep: "d1", mod: "new", add: "d4" },
    pending: ["held"],
    appliedAtStamp: [],
  });
  assert.deepEqual(diff, ["add", "mod", "del"]);
  assert.equal(typeof ZenSpacesSyncModel.hasPendingChanges, "function");
});

test("urlbar action fuzzy scoring prioritizes exact and prefix matches", () => {
  assert.equal(scoreActionMatch("Close Tab", "close tab", false), 1_000_000);
  assert.ok(
    scoreActionMatch("Close Tab", "close tab", false) >
      scoreActionMatch("Reopen Closed Tab", "close tab", false)
  );
  assert.ok(
    scoreActionMatch("Close Tab Now", "close tab", false) >
      scoreActionMatch("Reopen Closed Tab", "close tab", false)
  );
  assert.equal(scoreActionMatch("Settings", "", true), 100);
  assert.equal(scoreActionMatch("Settings", "", false), 0);
  assert.ok(scoreActionMatch("a b", "ab", true) > 30);
  assert.equal(scoreActionMatch("a b", "ab", false), 0);
});

test("split view applyGridLayout matches browser_split_inset_checks and handles subtrees and resize", () => {
  const makeTab = () => {
    const container = { style: { inset: "" } };
    return {
      linkedBrowser: {
        closest: sel => (sel === ".browserSidebarContainer" ? container : null),
      },
      _container: container,
    };
  };
  const makeSplitterEl = orient => {
    const el = {
      orient,
      style: { inset: "" },
      attributes: { orient },
      getAttribute: k => el.attributes[k],
      remove() {
        el.removed = true;
      },
    };
    return el;
  };
  const splitter = window.gZenViewSplitter;
  const createdSplitters = [];
  splitter.overlay = {
    querySelector: () => null,
    replaceChildren() {
      createdSplitters.length = 0;
    },
    insertAdjacentElement(_, el) {
      createdSplitters.push(el);
    },
  };
  splitter._splitNodeToSplitters = new Map();
  splitter._tabToSplitNode = new WeakMap();
  splitter.createSplitter = (orient, parentNode, idx) => {
    const el = makeSplitterEl(orient);
    el.gridIdx = idx;
    el.parentSplitNode = parentNode;
    createdSplitters.push(el);
    return el;
  };
  splitter.maybeDisableOpeningTabOnSplitView = () => {};
  splitter.actionsPanel = { hidePopup() {} };

  // 2-tab side by side (browser_split_inset_checks.js)
  const tabs2 = [makeTab(), makeTab()];
  const tree2 = splitter.calculateLayoutTree(tabs2, "grid");
  assert.equal(splitter.applyGridLayout(tree2), true);
  assert.equal(tabs2[0]._container.style.inset, "0% 50% 0% 0%");
  assert.equal(tabs2[1]._container.style.inset, "0% 0% 0% 50%");
  assert.equal(splitter.applyGridLayout(tree2), false);
  assert.equal(createdSplitters.length, 1);
  assert.equal(createdSplitters[0].getAttribute("orient"), "vertical");

  // Rearranging two panes from side-by-side to stacked leaves one horizontal splitter.
  splitter.currentView = 0;
  splitter._data = [{ layoutTree: tree2, tabs: tabs2 }];
  const [first, second] = tree2.children;
  splitter.removeNode(first);
  splitter.splitIntoNode(second, first, "top", 0.5);
  splitter.applyGridLayout(splitter._data[0].layoutTree);
  const liveSplitters = createdSplitters.filter(el => !el.removed);
  assert.deepEqual(
    liveSplitters.map(el => el.getAttribute("orient")),
    ["horizontal"]
  );

  // 3-tab grid (browser_split_inset_checks.js)
  splitter.removeSplitters();
  const tabs3 = [makeTab(), makeTab(), makeTab()];
  const tree3 = splitter.calculateLayoutTree(tabs3, "grid");
  assert.equal(splitter.applyGridLayout(tree3), true);
  assert.equal(tabs3[0]._container.style.inset, "0% 50% 50% 0%");
  assert.equal(tabs3[1]._container.style.inset, "50% 50% 0% 0%");
  assert.equal(tabs3[2]._container.style.inset, "0% 0% 0% 50%");

  // Subtree applyGridLayout with non-zero positionToRoot
  const sub = tree3.children[0];
  sub.positionToRoot = { top: 0, right: 50, bottom: 0, left: 0 };
  assert.equal(splitter.applyGridLayout(sub), false);
  assert.equal(tabs3[0]._container.style.inset, "0% 50% 50% 0%");
  assert.equal(tabs3[1]._container.style.inset, "50% 50% 0% 0%");

  // Row/col grid types and error bounds
  for (const gridType of ["grid", "vsep", "hsep"]) {
    for (const count of [2, 3, 4]) {
      const tabs = Array.from({ length: count }, makeTab);
      const root = splitter.calculateLayoutTree(tabs, gridType);
      splitter.removeSplitters();
      splitter.applyGridLayout(root);
      for (const tab of tabs) {
        assert.ok(tab._container.style.inset.includes("%"));
      }
    }
  }
  assert.throws(() => splitter.calculateLayoutTree([], "grid"));
  assert.throws(() => splitter.calculateLayoutTree([makeTab()], "grid"));
  assert.throws(() =>
    splitter.calculateLayoutTree(Array.from({ length: 5 }, makeTab), "grid")
  );
  assert.deepEqual(
    zenRust("splitResize", {
      sizes: [30, 30, 40],
      index: 1,
      movement: -35,
      minimum: 10,
    }),
    [15, 10, 75]
  );
  assert.deepEqual(
    zenRust("splitResize", {
      sizes: [50, 50],
      index: 0,
      movement: 65,
      minimum: 10,
    }),
    [90, 10]
  );
});

test("gradient generator Wave 4 math and getGradientForWorkspace cache/algorithm preservation", () => {
  const prevPrefs = globalThis.Services.prefs;
  const prevWs = globalThis.gZenWorkspaces;
  globalThis.Services.prefs = {
    prefHasUserValue: key => sharedPrefs.has(key),
    getBoolPref: (key, fallback = false) => sharedPrefs.get(key) ?? fallback,
    getStringPref: (key, fallback = "") => sharedPrefs.get(key) ?? fallback,
    setStringPref: (key, value) => sharedPrefs.set(key, value),
    clearUserPref: key => sharedPrefs.delete(key),
    addObserver() {},
    removeObserver() {},
  };
  globalThis.gZenWorkspaces = {
    shouldHaveWorkspaces: false,
    privateWindowOrDisabled: true,
    workspaceElement: () => null,
  };
  try {
    const picker = new nsZenThemePicker();
    picker.windowSchemeType = 1;
    picker.darkModeBias = "0.5";
    assert.deepEqual(picker.hslToRgb(0, 1, 0.5), [255, 0, 0]);
    assert.deepEqual(picker.hslToRgb(0, 0, 0.5), [128, 128, 128]);
    assert.deepEqual(picker.rgbToHsl(255, 0, 0), [0, 1, 0.5]);
    assert.deepEqual(picker.hsbToRgb(120, 1, 1), [0, 255, 0]);
    assert.deepEqual(picker.hexToRgb("#abc"), [170, 187, 204]);
    assert.deepEqual(picker.hexToRgb("102030"), [16, 32, 48]);
    assert.throws(() => picker.hexToRgb("#12"));
    const initPos = picker.calculateInitialPosition([255, 0, 0]);
    assert.ok(Math.abs(initPos.x - 183.82) < 0.01);
    assert.ok(Math.abs(initPos.y - 182.0) < 0.01);
    assert.equal(picker.getPrimaryColor([]), undefined);
    assert.deepEqual(
      picker.getPrimaryColor([
        { c: [1, 2, 3] },
        { c: [4, 5, 6], isPrimary: true },
      ]),
      [4, 5, 6]
    );
    assert.deepEqual(
      picker.getPrimaryColor([
        { c: [1, 1, 1] },
        { c: [2, 2, 2] },
        { c: [3, 3, 3] },
      ]),
      [2, 2, 2]
    );
    // Wave path interpolation across boundaries
    assert.equal(
      zenRust("gradientInterpolateWavePath", { progress: 0 }),
      "M 51.373 27.395 L 367.037 27.395"
    );
    assert.equal(
      zenRust("gradientInterpolateWavePath", { progress: 0.0005 }),
      "M 51.373 27.395 L 367.037 27.395"
    );
    const waveMid = zenRust("gradientInterpolateWavePath", { progress: 0.5 });
    assert.ok(waveMid.startsWith("M 51.373 ") && !waveMid.includes("-0 "));
    assert.ok(
      zenRust("gradientInterpolateWavePath", { progress: 0.9995 }).includes(
        "C 60.14 -8.503"
      )
    );

    // Mirrors browser_theme_algorithm.js
    const other = {
      uuid: "test-theme-algorithm-other",
      theme: {
        type: "gradient",
        gradientColors: [
          {
            c: [120, 40, 200],
            isCustom: false,
            algorithm: "complementary",
            isPrimary: true,
            lightness: 40,
            position: { x: 10, y: 10 },
            type: "primary",
          },
        ],
        opacity: 0.5,
        texture: 0,
      },
    };
    picker.useAlgo = "analogous";
    picker.invalidateGradientCache(other.uuid);
    const rendered = picker.getGradientForWorkspace(other);
    assert.ok(rendered.gradient);
    assert.equal(picker.useAlgo, "analogous");
    assert.equal(picker.getGradientForWorkspace(other), rendered);
    picker.invalidateGradientCache(other.uuid);
    assert.notEqual(picker.getGradientForWorkspace(other), rendered);
    picker.invalidateGradientCache(other.uuid);

    // Platform × scheme × transparency × toolbar matrix
    for (const platform of ["linux", "macosx", "win"]) {
      for (const isDarkMode of [true, false]) {
        for (const canBeTransparent of [true, false]) {
          for (const forToolbar of [true, false]) {
            const out = zenRust("gradientBuild", {
              colors: [],
              forToolbar,
              ctx: {
                isDarkMode,
                canBeTransparent,
                allowTransparencyOnSidebar: false,
                currentOpacity: 0.5,
                minOpacity: 0,
                maxOpacity: 1,
                darkModeBias: 0.5,
                useSystemColors: false,
                platform,
              },
            });
            assert.equal(typeof out, "string");
            assert.ok(out.length > 0);
          }
        }
      }
    }
  } finally {
    globalThis.Services.prefs = prevPrefs;
    globalThis.gZenWorkspaces = prevWs;
  }
});

test("site search dump sweep, all 51 KBS conflict defaults, and share 200-entry cache cap", async () => {
  const dump = JSON.parse(read("../src/zen/urlbar/ZenSiteSearchDump.json"));
  assert.ok(dump.sites.length > 0);
  for (const site of dump.sites) {
    const resolved = ZenSiteSearch.getById(site.id);
    assert.equal(resolved?.id, site.id);
    assert.equal(resolved?.color, site.color);
    for (const kw of site.keywords) {
      assert.equal(
        ZenSiteSearch.match(kw, "")?.id,
        site.id,
        `${site.id}:${kw}`
      );
    }
    assert.equal(
      ZenSiteSearch.urlFor(resolved, "a b&c"),
      site.searchUrl.replace("{searchTerms}", "a%20b%26c")
    );
  }
  assert.equal(ZenSiteSearch.match("youtube.com/watch", ""), null);

  installedEngines.splice(
    0,
    installedEngines.length,
    {
      name: "Zen Test Engine",
      aliases: ["zte"],
      searchUrlDomain: "zen-engine.example.com",
    },
    {
      name: "No Domain Engine",
      aliases: [],
      searchUrlDomain: "",
    }
  );
  try {
    ZenSiteSearch.observe();
    await new Promise(resolve => setImmediate(resolve));
    for (const value of ["zte", "zen test engine", "zen-engine.example.com"]) {
      assert.deepEqual(ZenSiteSearch.match(value, value), {
        engineName: "Zen Test Engine",
      });
    }
    assert.equal(ZenSiteSearch.match("", ""), null);
  } finally {
    installedEngines.length = 0;
    ZenSiteSearch.observe();
    await new Promise(resolve => setImmediate(resolve));
  }

  const conflicts = zenRust("kbsDefaultConflicts");
  assert.equal(conflicts.length, 51);
  let zenCount = 0;
  let siteCount = 0;
  for (const [id, val] of conflicts) {
    assert.equal(ZenKeyboardShortcuts.getDefaultConflict(id), val);
    if (val === "zen") zenCount++;
    if (val === "website") siteCount++;
  }
  assert.equal(zenCount, 17);
  assert.equal(siteCount, 34);

  // Share cache cap (200 entries)
  const many = Array.from({ length: 210 }, (_, i) => ({
    hash: `h-${i}`,
    entry: {
      id: String(i),
      link: `https://example.com/space/${i}`,
      expiresAt: null,
      createdAt: i,
    },
    expiresAtMs: null,
  }));
  const capped = zenRust("sharePruneCache", { entries: many, nowMs: 0 });
  assert.equal(capped.length, 200);
  assert.equal(capped[0].hash, "h-209");
  assert.equal(capped[199].hash, "h-10");
});

test("ZenShareManager error descriptions, theme/icon/color serialization, and schema validation", async () => {
  const { ZenShareClient } = shareClientModule;
  const toasts = [];
  globalThis.gZenUIManager = {
    ...(globalThis.gZenUIManager ?? {}),
    showToast: (id, opts) => toasts.push({ id, opts }),
  };
  for (const [code, expected] of [
    ["auth", "zen-share-error-auth-description"],
    ["too-large", "zen-share-error-too-large-description"],
    ["rate-limited", "zen-share-error-rate-limited-description"],
    ["network", "zen-share-error-network-description"],
    ["empty", "zen-share-error-empty-description"],
    ["unknown", "zen-share-error-server-description"],
  ]) {
    window.gZenShareManager.showCreateError({ code });
    assert.equal(toasts.at(-1).opts.descriptionId, expected);
  }
  assert.equal(
    zenRust("shareImportErrorDesc", { code: "not-found" }),
    "zen-share-import-error-dead-description"
  );
  assert.equal(
    zenRust("shareImportErrorDesc", { code: "invalid-document" }),
    "zen-share-import-error-invalid-description"
  );
  assert.equal(
    zenRust("shareImportErrorDesc", { code: "other" }),
    "zen-share-error-network-description"
  );
  const serializedTheme = zenRust("shareSerializeTheme", {
    theme: {
      type: "gradient",
      opacity: 0.7,
      texture: 0.3,
      gradientColors: [
        { c: [10, 20, 30], type: "explicit", isPrimary: true, lightness: 50 },
        { c: "#102030", isCustom: true, type: "custom" },
        { c: "color-mix(in srgb, red, blue)", isCustom: true, type: "custom" },
      ],
    },
  });
  assert.equal(serializedTheme.gradientColors.length, 2);
  assert.deepEqual(serializedTheme.gradientColors[1].c, [16, 32, 48]);
  assert.equal(serializedTheme.opacity, undefined);
  const valid = await ZenShareClient.validateDocument({
    version: "1",
    shared: { type: "space", name: "Demo", items: [], theme: serializedTheme },
  });
  assert.equal(valid.valid, true);
  assert.equal(
    zenRust("shareSerializeIcon", {
      icon: "moz-remote-image:1?url=chrome%3A%2F%2Fbrowser%2Ficon.svg",
    }),
    "chrome://browser/icon.svg"
  );
  assert.equal(
    zenRust("shareSerializeIcon", { icon: "javascript:alert(1)" }),
    ""
  );
});

test("ZenMods sanitizes names/props, compares versions, enforces HTTPS, filters OS prefs, and builds CSS", async () => {
  const mods = window.gZenMods;
  assert.equal(mods.sanitizeModName("My Cool Mod 2!"), "theme-My-Cool-Mod-");
  assert.equal(mods.sanitizeModName(undefined), "theme-undefined");
  assert.equal(zenRust("modSanitizeProp", { property: "a.b.c" }), "a-b-c");
  assert.equal(zenRust("modCompareVersions", { v1: "1.2", v2: "1.10" }), true);
  assert.equal(zenRust("modCompareVersions", { v1: "2.0", v2: "1.9" }), false);
  assert.equal(
    zenRust("modApiUrl", { modId: "demo-mod" }),
    "https://zen-browser.github.io/theme-store/themes/demo-mod/theme.json"
  );
  assert.equal(
    zenRust("modValidateAssetUrl", { url: "https://example.com/a.css" }),
    "ok"
  );
  assert.equal(
    zenRust("modValidateAssetUrl", { url: "http://example.com/a.css" }),
    "non-https"
  );
  assert.equal(
    zenRust("modValidateAssetUrl", { url: "javascript:alert(1)" }),
    "non-https"
  );
  assert.equal(zenRust("modValidateAssetUrl", { url: "not a url" }), "invalid");
  assert.deepEqual(
    zenRust("modFilterPreferences", {
      preferences: [
        { property: "a", disabledOn: ["linux"] },
        { property: "b", disabledOn: ["macos"] },
        { property: "c" },
      ],
      currentOs: "linux",
    }).map(p => p.property),
    ["b", "c"]
  );
  const stylesheet = zenRust("modBuildStylesheet", {
    timestamp: "Thu",
    mods: [
      {
        name: "Alpha",
        description: "Desc",
        author: "dev",
        readme: null,
        hasReadmeUrl: false,
        enabled: true,
        chromeCss: "body { color: red; }\n",
      },
      {
        name: "Off",
        description: "Skip",
        author: "dev",
        readme: null,
        hasReadmeUrl: false,
        enabled: false,
        chromeCss: "body { display: none; }\n",
      },
    ],
  });
  assert.ok(stylesheet.includes("/* Name: Alpha */"));
  assert.ok(!stylesheet.includes("/* Name: Off */"));
  assert.ok(stylesheet.endsWith("/* End of Zen Mods */\n"));

  // Exercise real getModPreferences OS filtering path via temporary IOUtils override
  const prevIO = globalThis.IOUtils;
  const prevOS = globalThis.gZenOperatingSystemCommonUtils;
  globalThis.IOUtils = {
    ...prevIO,
    exists: async () => true,
    readJSON: async () => [
      { property: "x", disabledOn: ["windows"] },
      { property: "y", disabledOn: ["linux"] },
    ],
  };
  globalThis.gZenOperatingSystemCommonUtils = {
    currentOperatingSystem: "linux",
  };
  try {
    const filtered = await mods.getModPreferences({
      id: "m1",
      name: "M1",
      preferences: "preferences.json",
    });
    assert.deepEqual(
      filtered.map(p => p.property),
      ["x"]
    );
  } finally {
    globalThis.IOUtils = prevIO;
    globalThis.gZenOperatingSystemCommonUtils = prevOS;
  }
});

test("RssLiveFolder and GithubLiveFolder exercise all options, filters, URL guards, and queries", async () => {
  const prevServices = globalThis.Services;
  globalThis.Services = {
    ...prevServices,
    prompt: {
      prompt(_win, _title, _text, input) {
        input.value = globalThis._testFeedPrompt;
        return true;
      },
    },
  };
  const toasts = [];
  const prevWinUI = globalThis.window.gZenUIManager;
  globalThis.window.gZenUIManager = {
    showToast: (id, opts) => toasts.push({ id, opts }),
  };
  globalThis.gZenUIManager = globalThis.window.gZenUIManager;
  try {
    const rss = new nsRssLiveFolderProvider({
      id: "rss-1",
      state: {
        url: "https://example.com/feed.xml",
        maxItems: 25,
        timeRange: 6 * 3600 * 1000,
      },
      manager: { window },
    });
    const rssOpts = rss.options;
    assert.equal(rssOpts.length, 3);
    assert.deepEqual(
      rssOpts[1].options.map(o => o.value),
      [5, 10, 25, 50]
    );
    assert.equal(rssOpts[1].options[2].checked, true);
    assert.equal(rssOpts[2].options[1].type, "separator");
    assert.equal(rssOpts[2].options[3].checked, true);

    await rss.onOptionTrigger({
      getAttribute: k => (k === "option-key" ? "maxItems" : "50"),
    });
    assert.equal(rss.state.maxItems, 50);
    await rss.onOptionTrigger({
      getAttribute: k => (k === "option-key" ? "timeRange" : "0"),
    });
    assert.equal(rss.state.timeRange, 0);

    globalThis._testFeedPrompt = "https://example.com/new.xml";
    assert.equal(
      await nsRssLiveFolderProvider.promptForFeedUrl(window),
      "https://example.com/new.xml"
    );
    globalThis._testFeedPrompt = "javascript:alert(1)";
    assert.equal(await nsRssLiveFolderProvider.promptForFeedUrl(window), null);
    assert.equal(toasts.at(-1).id, "zen-live-folder-rss-invalid-url-title");

    assert.equal(zenRust("rssValidRoot", { localName: "rss" }), true);
    assert.equal(zenRust("rssValidRoot", { localName: "feed" }), true);
    assert.equal(zenRust("rssValidRoot", { localName: "RDF" }), true);
    assert.equal(zenRust("rssValidRoot", { localName: "html" }), false);
    assert.deepEqual(
      zenRust("rssFilterItems", {
        items: [
          { url: "javascript:alert(1)", hasDate: true, dateMs: 2000 },
          { url: "data:text/html,hi", hasDate: true, dateMs: 2000 },
          { url: "file:///etc/passwd", hasDate: true, dateMs: 2000 },
          { url: "about:config", hasDate: true, dateMs: 2000 },
          {
            url: "chrome://browser/content/browser.xhtml",
            hasDate: true,
            dateMs: 2000,
          },
          { url: "https://example.com/ok", hasDate: true, dateMs: 2000 },
        ],
        timeRange: 1000,
        cutoffTime: 1000,
        maxItems: 10,
      }),
      [5]
    );

    const ghPr = new nsGithubLiveFolderProvider({
      id: "gh-1",
      state: {
        type: "pull-requests",
        repos: ["z/repo", "a/repo"],
        options: {
          authorMe: false,
          assignedMe: false,
          reviewRequested: false,
          includeDrafts: false,
          repoExcludes: ["b/repo"],
        },
      },
      manager: { window },
    });
    assert.equal(await ghPr.fetchItems(), "zen-live-folder-github-no-filter");
    const prOpts = ghPr.options;
    assert.equal(prOpts[2].hidden, false);
    assert.equal(prOpts[3].hidden, false);
    assert.equal(prOpts[5].disabled, false);
    assert.deepEqual(
      prOpts[5].options.slice(0, 3).map(o => [o.value, o.checked]),
      [
        ["a/repo", true],
        ["b/repo", false],
        ["z/repo", true],
      ]
    );
    const ghIssues = new nsGithubLiveFolderProvider({
      id: "gh-2",
      state: { type: "issues", repos: [], options: {} },
      manager: { window },
    });
    assert.equal(ghIssues.options[2].hidden, true);
    assert.equal(ghIssues.options[3].hidden, true);
    assert.equal(ghIssues.options[5].disabled, true);
    const serialized = ghPr.serialize();
    assert.deepEqual(serialized.state.repos, ["z/repo", "a/repo"]);
    assert.deepEqual(serialized.state.options.repoExcludes, ["b/repo"]);
  } finally {
    globalThis.Services = prevServices;
    globalThis.window.gZenUIManager = prevWinUI;
    delete globalThis._testFeedPrompt;
  }
});

test("spaces sync Wave 4 builtin IDs, tab identity, and childSequence cycle guard", () => {
  assert.equal(zenRust("syncBuiltinId", { guid: "builtin-1" }), 1);
  assert.equal(zenRust("syncBuiltinId", { guid: "builtin-4" }), 4);
  assert.equal(zenRust("syncBuiltinId", { guid: "builtin-5" }), null);
  assert.equal(zenRust("syncBuiltinId", { guid: "custom" }), null);
  assert.equal(
    zenRust("syncTabIdentity", {
      input: {
        pinned: true,
        essential: false,
        initialUrl: "about:blank",
        initialTitle: null,
        initialImage: null,
        entries: [{ url: "https://live.example", title: "Live" }],
        index: 1,
        hasStaticIcon: false,
        image: "chrome://icon.svg",
      },
    }).url,
    "https://live.example"
  );
  assert.deepEqual(
    zenRust("syncChildSequence", {
      input: {
        allTabs: [
          {
            zenSyncId: "t1",
            groupId: null,
            zenEssential: false,
            zenWorkspace: "ws1",
          },
          {
            zenSyncId: "t2",
            groupId: "cyc-a",
            zenEssential: false,
            zenWorkspace: "ws1",
          },
          {
            zenSyncId: "t3",
            groupId: "f2",
            zenEssential: false,
            zenWorkspace: "ws1",
          },
        ],
        syncableTabIds: ["t1", "t2", "t3"],
        splitIds: [],
        splitParents: {},
        splitWs: {},
        folders: [
          { id: "cyc-a", parentId: "cyc-b", workspaceId: "ws1" },
          { id: "cyc-b", parentId: "cyc-a", workspaceId: "ws1" },
          { id: "f1", parentId: null, workspaceId: "ws1" },
          { id: "f2", parentId: "f1", workspaceId: "ws1" },
        ],
        scope: { space: "ws1", folder: null },
      },
    }),
    ["t1", "f1"]
  );
});
