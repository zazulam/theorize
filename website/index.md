---
layout: home

hero:
  name: Theorize
  text: An integrated maths environment
  tagline: Write mathematics as live documents, see every object you make, check what you claim, learn with built-in courses, and work with your AI agent alongside.
  image:
    src: /readme/icon.png
    alt: Theorize
  actions:
    - theme: brand
      text: Download
      link: https://github.com/zazulam/theorize/releases/latest
    - theme: alt
      text: Get started
      link: /guide/install
    - theme: alt
      text: Courses
      link: /courses

features:
  - title: Live scratchpads
    details: Markdown with typeset maths and cells, in Theorize’s own maths language (instant, no setup) or Python (NumPy, SymPy, PyTorch, JAX, Sage). Cells re-run as you type.
  - title: Every object has views
    details: Phase planes, plots, surfaces, domain colouring, linear maps, spectra, Cayley graphs, subgroup lattices, character tables, models and their loss landscapes, all interactive and linked.
  - title: Claims you can trust
    details: Check a statement and Theorize tests it on every run, across parameter sliders and sweeps, and records the result.
  - title: Lessons and quizzes
    details: Six courses from first principles, with checked exercises, and quizzes your AI agent writes for you and adapts as you go.
  - title: Your agent, in the loop
    details: Claude Code, Codex, Gemini CLI or any ACP or MCP agent can read, run, query and propose edits you review.
  - title: History
    details: Every run is recorded. Reopen it, compare two, freeze a figure, or export a self-contained HTML page. A Jupyter kernel can drive a scratchpad, too.
---

<div class="home-media">

![The Van der Pol oscillator: dragging mu stretches its limit cycle from a circle into a relaxation oscillation, with trajectories winding onto it](/readme/van-der-pol.gif)

</div>

<style>
.home-media { max-width: 1152px; margin: 48px auto 0; padding: 0 24px; }
.home-media img { border-radius: 12px; box-shadow: 0 8px 32px rgba(0, 0, 0, 0.18); }
</style>
