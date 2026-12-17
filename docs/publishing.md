---
title: Write documentation
---

# Write documentation

The pages live in `docs/`. A Docusaurus site in `website/` renders them. The
`website/` folder holds only the theme and the build configuration.

## Preview the site

1. Install Node 20 or newer.
2. Start the site:

   ```sh
   make docs
   ```

3. Open `http://localhost:3000/oink/`.

The first run installs the site dependencies. The page reloads when you save a
file in `docs/` or `website/`.

## Add a page

1. Choose one type for the page. Each type has its own sidebar section:

   | Type | Section | Purpose | Example |
   | --- | --- | --- | --- |
   | Tutorial | Get started | Teaches a beginner by building something | [Write your first game](first-game.md) |
   | How-to | Guides | Gives the steps to one goal | [Play on a Kobo](kobo.md) |
   | Explanation | Concepts | Says how something works and why | [Architecture](architecture.md) |
   | Reference | Reference | Lists facts to look up | [YAML reference](reference/yaml.md) |

   If the content needs two types, write two pages and link them.

2. Create a Markdown file. Put a reference page in `docs/reference/` and every
   other page in `docs/`.
3. Add the title at the top:

   ```markdown
   ---
   title: Page title
   ---
   ```

   On a reference page, also add `sidebar_position` to set its place in the
   Reference section.

4. For a page outside `docs/reference/`, add its file name without `.md` to
   its section in `website/sidebars.js`.
5. Add the page to the [index](index.md) and to `documentation.md` in the
   repository root.

Use plain Markdown, without React components. Link to other pages with relative
paths that keep the `.md` extension, such as `[YAML](reference/yaml.md)`.

## Update a reference page

When you change an Ink function, a scene tag, a YAML field, or a public Rust API,
change its reference page in the same commit. Document the argument types, the
defaults, the return value, the errors, and the side effects.

Put plans in GitHub issues, not in these pages.

## Test your changes

1. Run `make test`. It compiles and plays every Ink example in `rulebook.md`,
   `reference/checks.md`, `reference/state.md`, and `reference/ink-api.md`.
2. Run `make docs-build`. It builds the site into `website/build` and fails on a
   broken link.
3. To look at that build, run `make docs-serve`.

The test reads the second YAML block of `rulebook.md` as the rulebook for that
page, so keep the blocks in order. No test checks the other YAML examples or the
tutorial. Run those yourself.

## Publish

Merge to `main`. The workflow in `.github/workflows/docs.yml` publishes the site
to [GitHub Pages](https://fabriziosestito.github.io/oink/) when `docs/`,
`website/`, or the workflow changes. It also builds the site on pull requests.

The repository settings must use "GitHub Actions" as the GitHub Pages source.

## Change the display modes

The site has a color mode and an e-paper mode, and each one has a light and a
dark version. The reader switches them in the top bar, and the browser remembers
the choice. Color is the default. To change it, edit
`website/src/plugins/displayModeInit.js`.
