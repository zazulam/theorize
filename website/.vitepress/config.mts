import fs from "node:fs";
import path from "node:path";
import { defineConfig } from "vitepress";

const repo = "https://github.com/zazulam/theorize";
// Written by scripts/sync.mjs from the help pages.
const helpSidebar = JSON.parse(fs.readFileSync(path.resolve(__dirname, "../help/sidebar.json"), "utf8"));

export default defineConfig({
  title: "Theorize",
  description:
    "An integrated maths environment: live documents, interactive views, checked claims, courses with AI-written quizzes, and your AI agent alongside.",
  base: "/theorize/",
  cleanUrls: true,
  lastUpdated: true,
  head: [["link", { rel: "icon", type: "image/png", href: "/theorize/readme/icon.png" }]],
  markdown: {
    math: true,
    // A small grammar for Theorize's maths language: comments, strings, numbers, keywords.
    languages: [
      {
        name: "th",
        scopeName: "source.th",
        patterns: [
          { match: "#.*$", name: "comment.line.number-sign.th" },
          { begin: '"', end: '"', name: "string.quoted.double.th" },
          { match: "\\b(check|param|for|in|if|else|true|false)\\b", name: "keyword.control.th" },
          { match: "\\b\\d+(\\.\\d+)?([eE][-+]?\\d+)?\\b", name: "constant.numeric.th" },
          { match: "~=|==|<=|>=|->|[-+*/^×=<>]", name: "keyword.operator.th" },
        ],
      },
    ],
  },
  themeConfig: {
    logo: "/readme/icon.png",
    nav: [
      { text: "Guide", link: "/guide/install", activeMatch: "/guide/" },
      { text: "Courses", link: "/courses" },
      { text: "Create a course", link: "/help/lessons/first-course", activeMatch: "/help/lessons/(first-course|exercise-patterns|publishing|authoring)" },
      { text: "Help", link: "/help/", activeMatch: "/help/" },
      { text: "Download", link: `${repo}/releases/latest` },
    ],
    sidebar: {
      "/guide/": [
        {
          text: "Guide",
          items: [
            { text: "Install", link: "/guide/install" },
            { text: "A tour", link: "/guide/tour" },
            { text: "Agents and the command line", link: "/guide/agents" },
            { text: "Build from source", link: "/guide/build" },
          ],
        },
      ],
      "/help/": helpSidebar,
    },
    search: { provider: "local" },
    socialLinks: [{ icon: "github", link: repo }],
    editLink: {
      // Help pages are generated from help/ at the repository root; the rest live here.
      // (This function runs in the browser, so it can't use `repo` from this file.)
      pattern: ({ filePath }) =>
        filePath.startsWith("help/")
          ? `https://github.com/zazulam/theorize/edit/main/${filePath}`
          : `https://github.com/zazulam/theorize/edit/main/website/${filePath}`,
      text: "Edit this page on GitHub",
    },
    footer: {
      message: "Released under the MIT License.",
      copyright: "© 2026 The Theorize authors",
    },
  },
});
