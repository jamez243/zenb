// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

import { nsZenLiveFolderProvider } from "resource:///modules/zen/ZenLiveFolder.sys.mjs";
import { zenRust } from "resource:///modules/ZenRust.sys.mjs";

const lazy = {};

ChromeUtils.defineESModuleGetters(lazy, {
  ZenLittleWindow:
    "resource:///modules/zen/littlewindow/ZenLittleWindow.sys.mjs",
  authorName: "resource:///modules/zen/integrations/ZenGithubPulls.sys.mjs",
  pullItem: "resource:///modules/zen/integrations/ZenGithubPulls.sys.mjs",
});

const LOGIN_URL = "https://github.com/login";

export class nsGithubLiveFolderProvider extends nsZenLiveFolderProvider {
  static type = "github";

  constructor({ id, state, manager }) {
    super({ id, state, manager });

    this.state.type = state.type;
    this.state.url =
      this.state.type === "pull-requests"
        ? "https://github.com/pulls"
        : "https://github.com/issues/assigned";

    this.state.options = state.options ?? {};
    this.state.repos = new Set(state.repos ?? []);
    this.state.options.repoExcludes = new Set(state.options.repoExcludes ?? []);
  }

  #queryInput() {
    return {
      folderType: this.state.type ?? null,
      isJsonApi: Boolean(this.state.isJsonApi),
      authorMe: this.state.options.authorMe ?? false,
      assignedMe: this.state.options.assignedMe ?? true,
      reviewRequested: this.state.options.reviewRequested ?? false,
      includeDrafts: this.state.options.includeDrafts ?? true,
      repoExcludes: Array.from(this.state.options.repoExcludes),
    };
  }

  async fetchItems() {
    try {
      const { hasAnyFilter } = zenRust("githubBuildQueries", {
        input: this.#queryInput(),
      });

      if (!hasAnyFilter) {
        return "zen-live-folder-github-no-filter";
      }

      if (
        this.state.type === "pull-requests" &&
        typeof this.state.isJsonApi !== "boolean" &&
        !Services.prefs.getBoolPref(
          "zen.live-folders.github.skip-new-pr-ui-check",
          false
        )
      ) {
        const { text, status } = await this.fetch(this.state.url, {
          headers: {
            Accept: "application/json,text/html",
          },
        });
        if (status === 404) {
          return "zen-live-folder-github-no-auth";
        }
        // Don't decide the page format from an error response, try again on
        // the next fetch instead.
        if (status !== 200) {
          return "zen-live-folder-failed-fetch";
        }
        try {
          JSON.parse(text);
          this.state.isJsonApi = true;
        } catch {
          this.state.isJsonApi = false;
        }
      }

      const queries = this.#buildSearchOptions();
      const requests = await Promise.all(
        queries.map(query => {
          const url = new URL(this.state.url);
          url.searchParams.set("q", query);

          if (this.state.type === "pull-requests") {
            return this.parsePullRequests(url.href);
          }

          return this.parseIssues(url.href);
        })
      );

      const combinedItems = new Map();
      const combinedActiveRepos = new Set();

      for (const { status, items, activeRepos } of requests) {
        // Assume no auth
        if (status === 404) {
          return "zen-live-folder-github-no-auth";
        }

        // Any other error (rate limit, server error) is a failed fetch, not an
        // empty result. Otherwise every tab in the folder gets closed and the
        // known repositories are cleared.
        if (status !== 200) {
          return "zen-live-folder-failed-fetch";
        }

        if (items) {
          for (const item of items) {
            combinedItems.set(item.id, item);
          }
        }

        if (activeRepos) {
          for (const repo of activeRepos) {
            combinedActiveRepos.add(repo);
          }
        }
      }

      this.state.repos = combinedActiveRepos;
      return Array.from(combinedItems.values());
    } catch (error) {
      console.error("Error fetching or parsing GitHub issues:", error);
      return "zen-live-folder-failed-fetch";
    }
  }

  async parsePullRequests(url) {
    const { text, status } = await this.fetch(url, {
      headers: {
        Accept: "application/json,text/html",
      },
    });

    if (status !== 200) {
      return { status };
    }

    let parsedJson = null;
    try {
      parsedJson = JSON.parse(text);
      this.state.isJsonApi = true;
    } catch {
      if (this.state.isJsonApi) {
        this.state.isJsonApi = false;
        // throw to indicate user to re-try (Url may contain invalid params for non-json /pulls)
        throw new Error("Unexpected content type");
      }
    }

    if (parsedJson) {
      const results =
        parsedJson.payload.pullsDashboardSurfaceContentRoute.results;

      const items = [];
      const activeRepos = new Set();

      for (const pr of results) {
        activeRepos.add(pr.repoNameWithOwner);
        items.push({
          id: `${pr.repoNameWithOwner}#${pr.number}`,
          title: pr.title,
          subtitle: lazy.authorName(pr.author.displayLogin),
          icon: "chrome://browser/content/zen-images/favicons/github.svg",
          url: pr.permalink,
          details: lazy.pullItem(pr),
        });
      }

      return {
        status,

        items,
        activeRepos,
      };
    }
    const document = new DOMParser().parseFromString(text, "text/html");
    const issues = document.querySelectorAll("div[id^=issue_]");

    const items = [];
    const activeRepos = new Set();

    if (issues.length) {
      const authors = document.querySelectorAll(".opened-by a");
      const titles = document.querySelectorAll("a[id^=issue_]");

      for (let i = 0; i < issues.length; i++) {
        const author = authors[i].textContent;
        const title = titles[i].textContent;

        const repo = titles[i].previousElementSibling.textContent.trim();
        if (repo) {
          activeRepos.add(repo);
        }

        const idMatch = authors[i].parentElement.textContent
          .match(/#[0-9]+/)
          .shift();

        items.push({
          title,
          subtitle: lazy.authorName(author),
          icon: "chrome://browser/content/zen-images/favicons/github.svg",
          url: new URL(titles[i].href, this.state.url),
          id: `${repo}${idMatch}`,
        });
      }
    }

    return {
      status,

      items,
      activeRepos,
    };
  }

  async parseIssues(url) {
    const { text, status } = await this.fetch(url);

    if (status !== 200) {
      return { status };
    }

    const document = new DOMParser().parseFromString(text, "text/html");
    const links = document.querySelectorAll(
      'a[data-testid="issue-listitem-title-link"]'
    );
    const items = [];
    const activeRepos = new Set();

    for (const link of links) {
      const issueUrl = new URL(link.getAttribute("href"), this.state.url);
      const pathMatch = zenRust("githubParseIssuePath", {
        pathname: issueUrl.pathname,
      });
      if (!pathMatch) {
        continue;
      }

      const { repo, number } = pathMatch;
      activeRepos.add(repo);

      const author = link
        .closest("li")
        ?.querySelector('[data-testid="author-filter-link"]')
        ?.lastChild?.textContent.trim();

      items.push({
        title: link.textContent.trim(),
        subtitle: lazy.authorName(author),
        icon: "chrome://browser/content/zen-images/favicons/github.svg",
        url: issueUrl.href,
        id: `${repo}#${number}`,
      });
    }

    return {
      status,

      items,
      activeRepos,
    };
  }

  #buildSearchOptions() {
    return zenRust("githubBuildQueries", {
      input: this.#queryInput(),
    }).queries;
  }

  get options() {
    return zenRust("githubOptions", {
      input: {
        folderType: this.state.type ?? null,
        authorMe: this.state.options.authorMe ?? false,
        assignedMe: this.state.options.assignedMe ?? true,
        reviewRequested: this.state.options.reviewRequested ?? false,
        includeDrafts: this.state.options.includeDrafts ?? true,
        repos: Array.from(this.state.repos),
        repoExcludes: Array.from(this.state.options.repoExcludes),
      },
    });
  }

  onOptionTrigger(option) {
    super.onOptionTrigger(option);

    const key = option.getAttribute("option-key");
    const checked = option.hasAttribute("checked");
    if (!this.options.some(x => x.key === key)) {
      return;
    }

    if (key === "repoExclude") {
      const repo = option.getAttribute("option-value");
      if (!repo) {
        return;
      }

      const excluded = this.state.options.repoExcludes;
      if (checked) {
        excluded.delete(repo);
      } else {
        excluded.add(repo);
      }

      this.state.options.repoExcludes = excluded;
    } else {
      this.state.options[key] = checked;
    }

    this.refresh();
    this.requestSave();
  }

  async onActionButtonClick(errorId) {
    super.onActionButtonClick(errorId);

    switch (errorId) {
      case "zen-live-folder-github-no-auth": {
        const win = this.manager.window;
        if (!lazy.ZenLittleWindow.open({ openerWindow: win, url: LOGIN_URL })) {
          win.gBrowser.selectedTab = win.gBrowser.addTrustedTab(LOGIN_URL);
        }
        break;
      }
      case "zen-live-folder-github-no-filter": {
        this.refresh();
        break;
      }
    }
  }

  serialize() {
    return {
      state: {
        ...this.state,
        repos: Array.from(this.state.repos),
        options: {
          ...this.state.options,
          repoExcludes: Array.from(this.state.options.repoExcludes),
        },
      },
    };
  }
}
