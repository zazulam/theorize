// Build the site's generated pages from the repository, so there is one source:
//
// - help/**/*.md  → website/help/ (the app's help pages), with Theorize's maths shorthand
//   compiled to LaTeX by the same Rust code the app uses (its WebAssembly build), links
//   made site-relative, and each page's `related` list added at the end;
// - lessons/courses/*/course.toml and lesson titles → website/courses.md;
// - assets/readme/* → website/public/readme/ (pictures for the home page).
//
// Needs the app's WebAssembly bindings: `npm run wasm` in web/ (or `just wasm`).

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const site = path.resolve(here, "..");
const root = path.resolve(site, "..");

// ---------- maths shorthand → LaTeX (the app's own compiler) ----------

const pkg = path.join(root, "web/src/wasm/pkg");
if (!fs.existsSync(path.join(pkg, "theorize_wasm_bg.wasm"))) {
  console.error("sync: web/src/wasm/pkg is missing; build it first with `npm run wasm` in web/ (or `just wasm`).");
  process.exit(1);
}
const wasm = await import(path.join(pkg, "theorize_wasm.js"));
wasm.initSync({ module: fs.readFileSync(path.join(pkg, "theorize_wasm_bg.wasm")) });

/** LaTeX for a maths span's inner source, by the editor's rules (web/src/editor/math.ts). */
function mathLatex(src) {
  let s = src.trim();
  if (s.startsWith("!")) return s.slice(1).trim();
  let force = false;
  if (s.startsWith("~")) {
    s = s.slice(1).trim();
    force = true;
  }
  if (!force && s.includes("\\")) return s;
  try {
    return wasm.shorthandToLatex(s);
  } catch {
    return s;
  }
}

/** Replace `$…$` and `$$…$$` outside code spans and fenced blocks. */
function convertMaths(md) {
  const out = [];
  let fence = null;
  for (const line of md.split("\n")) {
    const f = line.match(/^\s*(`{3,}|~{3,})/);
    if (f) {
      if (fence === null) fence = f[1];
      else if (line.trim().startsWith(fence)) fence = null;
      out.push(line);
      continue;
    }
    if (fence !== null) {
      out.push(line);
      continue;
    }
    // Split off inline code so its dollars are left alone.
    const parts = line.split(/(`[^`]*`)/);
    out.push(
      parts
        .map((p) =>
          p.startsWith("`")
            ? p
            : p
                .replace(/\$\$([^$]+)\$\$/g, (_, m) => `$$${mathLatex(m)}$$`)
                .replace(/\$([^$\n]+)\$/g, (_, m) => `$${mathLatex(m)}$`),
        )
        .join(""),
    );
  }
  return out.join("\n");
}

// ---------- help pages ----------

function frontMatter(text) {
  const m = text.match(/^---\n([\s\S]*?)\n---\n/);
  if (!m) return [{}, text];
  const meta = {};
  for (const line of m[1].split("\n")) {
    const kv = line.match(/^(\w+):\s*(.*)$/);
    if (!kv) continue;
    let v = kv[2].trim();
    if (v.startsWith("[") && v.endsWith("]")) {
      v = v
        .slice(1, -1)
        .split(",")
        .map((s) => s.trim())
        .filter(Boolean);
    }
    meta[kv[1]] = v;
  }
  return [meta, text.slice(m[0].length)];
}

const helpSrc = path.join(root, "help");
const helpOut = path.join(site, "help");
fs.rmSync(helpOut, { recursive: true, force: true });

const pages = [];
for (const dir of fs.readdirSync(helpSrc, { withFileTypes: true })) {
  if (!dir.isDirectory()) continue;
  for (const f of fs.readdirSync(path.join(helpSrc, dir.name)).sort()) {
    if (!f.endsWith(".md")) continue;
    const slug = `${dir.name}/${f.slice(0, -3)}`;
    const [meta, body] = frontMatter(fs.readFileSync(path.join(helpSrc, dir.name, f), "utf8"));
    pages.push({ slug, folder: dir.name, meta, body });
  }
}
const titles = Object.fromEntries(pages.map((p) => [p.slug, p.meta.title ?? p.slug]));

function fixLinks(md, folder) {
  return md.replace(/\]\(([^)\s]+)\)/g, (all, target) => {
    if (/^[a-z]+:|^#|^\//.test(target)) return all;
    let [p, hash] = target.split("#");
    p = p.replace(/\.md$/, "");
    // `ml/spectra` names a page from the help root; `runs` a page beside this one.
    const slug = p.includes("/") ? p : `${folder}/${p}`;
    return `](/help/${slug}${hash ? `#${hash}` : ""})`;
  });
}

const yaml = (s) => JSON.stringify(String(s ?? ""));
for (const p of pages) {
  let body = convertMaths(fixLinks(p.body, p.folder));
  const related = Array.isArray(p.meta.related) ? p.meta.related.filter((r) => titles[r]) : [];
  if (related.length) {
    body += `\n\n## Related\n\n${related.map((r) => `- [${titles[r]}](/help/${r})`).join("\n")}\n`;
  }
  const fm = `---\ntitle: ${yaml(p.meta.title)}\ndescription: ${yaml(p.meta.summary)}\n---\n`;
  const out = path.join(helpOut, `${p.slug}.md`);
  fs.mkdirSync(path.dirname(out), { recursive: true });
  fs.writeFileSync(out, fm + body);
}

// The sidebar for /help/, in the folders' order below.
const groups = [
  ["lessons", "Lessons"],
  ["views", "Views"],
  ["algebra", "Algebra"],
  ["ml", "Machine learning"],
  ["history", "Runs and history"],
  ["reading", "Reading papers"],
  ["addons", "Add-ons"],
  ["interop", "Working with other tools"],
  ["writing", "Writing"],
  ["reference", "Reference"],
];
// Pages in reading order where alphabetical won't do; the rest follow alphabetically.
const pageOrder = {
  lessons: ["learning", "quizzes", "first-course", "exercise-patterns", "publishing", "authoring"],
  reference: ["language", "functions", "imports"],
  reading: ["papers", "lean-companions"],
};
const rank = (p) => {
  const order = pageOrder[p.folder] ?? [];
  const i = order.indexOf(p.slug.split("/")[1]);
  return i < 0 ? order.length : i;
};
pages.sort((a, b) => (a.folder === b.folder ? rank(a) - rank(b) || a.slug.localeCompare(b.slug) : 0));
const known = new Set(groups.map(([g]) => g));
for (const p of pages) {
  if (!known.has(p.folder)) {
    groups.push([p.folder, p.folder]);
    known.add(p.folder);
  }
}
const sidebar = groups
  .map(([folder, text]) => ({
    text,
    collapsed: false,
    items: pages
      .filter((p) => p.folder === folder)
      .map((p) => ({ text: p.meta.title ?? p.slug, link: `/help/${p.slug}` })),
  }))
  .filter((g) => g.items.length);
fs.writeFileSync(path.join(helpOut, "sidebar.json"), JSON.stringify(sidebar, null, 2));

fs.writeFileSync(
  path.join(helpOut, "index.md"),
  `---\ntitle: Help\n---\n# Help\n\nThe same pages Theorize shows in the app, and that AI agents read for reference.\n\n` +
    sidebar.map((g) => `## ${g.text}\n\n${g.items.map((i) => `- [${i.text}](${i.link})`).join("\n")}`).join("\n\n") +
    "\n",
);

// ---------- courses ----------

const coursesDir = path.join(root, "lessons/courses");
const tomlString = (text, key) => {
  const m = text.match(new RegExp(`^${key}\\s*=\\s*"((?:[^"\\\\]|\\\\.)*)"`, "m"));
  return m ? JSON.parse(`"${m[1]}"`) : "";
};
const courses = fs
  .readdirSync(coursesDir)
  .filter((d) => fs.existsSync(path.join(coursesDir, d, "course.toml")))
  .map((d) => {
    const toml = fs.readFileSync(path.join(coursesDir, d, "course.toml"), "utf8");
    const order = Number((toml.match(/^order\s*=\s*(\d+)/m) ?? [])[1] ?? 99);
    const list = (toml.match(/^lessons\s*=\s*\[([\s\S]*?)\]/m) ?? [])[1] ?? "";
    const files = [...list.matchAll(/"([^"]+)"/g)].map((m) => m[1]);
    const lessons = files.map((f) => {
      const md = fs.readFileSync(path.join(coursesDir, d, f), "utf8");
      return convertMaths(((md.match(/^#\s+(.+)$/m) ?? [])[1] ?? f).trim());
    });
    return { title: tomlString(toml, "title"), summary: tomlString(toml, "summary"), order, lessons };
  })
  .sort((a, b) => a.order - b.order);

fs.writeFileSync(
  path.join(site, "courses.md"),
  `---\ntitle: Courses\n---\n# Courses\n\n` +
    `Theorize comes with ${courses.length} courses, each starting from the beginning. In the app, choose ` +
    `**Lessons** in the launcher: every lesson is a live scratchpad, with exercises checked as you type, hints, ` +
    `worked solutions, and quizzes your AI agent writes for you. See [Learning with lessons](/help/lessons/learning).\n\n` +
    `You can also add courses from GitHub or a folder ([how](/help/lessons/learning#more-courses)), and ` +
    `[write your own](/help/lessons/first-course) and [publish them](/help/lessons/publishing).\n\n` +
    courses
      .map((c) => `## ${c.title}\n\n${c.summary}\n\n${c.lessons.map((l, i) => `${i + 1}. ${l}`).join("\n")}`)
      .join("\n\n") +
    "\n",
);

// ---------- pictures ----------

const pics = path.join(site, "public/readme");
fs.rmSync(pics, { recursive: true, force: true });
fs.mkdirSync(pics, { recursive: true });
for (const f of fs.readdirSync(path.join(root, "assets/readme"))) {
  fs.copyFileSync(path.join(root, "assets/readme", f), path.join(pics, f));
}

console.log(`sync: ${pages.length} help pages, ${courses.length} courses`);
