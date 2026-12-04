---
title: Learning with lessons
summary: The Lessons workspace, working through exercises, hints and solutions, and progress.
keywords: [lessons, course, exercise, learn, progress, hint, solution, help, tutor, agent, add course, github, folder, update]
related: [lessons/quizzes, lessons/first-course, lessons/publishing]
---
# Learning with lessons

**Launcher → Lessons** creates a Lessons workspace with the courses Theorize ships:
linear algebra, calculus and differential equations, abstract algebra, probability and
the maths of machine learning, transformers, and gradient boosting and tree ensembles. Each starts from the beginning. Open it
again later to get new lessons; lessons you've worked in are left as they are.

The **Lessons** panel lists the courses, their lessons and your progress (✓ done, ✗ not
right yet, · to do).

## Exercises

Each exercise has a prompt, an answer cell with `???` in it, and a hidden check.

1. Replace `???` with your answer (any expression or code: `s = (1, 8)`, `s = a + b`).
2. The cell runs as you type; the exercise turns ✓ when the check passes. If it shows ✗,
   the claim names what's being tested.
3. **Hint** shows a hint; **Solution** shows a worked solution. Neither changes your
   progress.

Everything else in a lesson is live too: change the examples, drag the sliders, add
your own cells.

## Getting help from your agent

**Help** on an exercise asks your AI agent to tutor you through it. It works like a good
teacher in office hours:

- it asks what you've tried, then guides with questions, the smallest nudge first;
- it reads your answer and which checks fail, and asks about the specific gap;
- when you get it right, it asks you to explain why, then goes through the solution with
  you if you like.

It won't give you the answer to an exercise you haven't finished, however you ask, and
it can't edit your answer cell. Its tools don't show it the hidden checks or the solution
until you're done. When you want the answer, the **Solution** button is yours to open.

You can also just ask the agent about an exercise in the panel (⌘I); it tutors the same
way.

## More courses

Courses can come from anywhere, not just the ones Theorize ships: a GitHub repository
someone publishes, or a folder (a class's shared drive, or your own).

- **In the app:** click **+** in the **Lessons** panel, or run *Add courses from GitHub
  or a folder* from the command palette. Enter `github:owner/repo` (or a github.com link,
  or choose a folder) and press **Preview**. You see the courses, how many lessons each
  has, which Python packs they need, and whether they contain Python cells. **Install**
  adds them to `courses/`.
- **From a terminal:** `theorize lessons add github:owner/repo/courses` (add `@v1.0` for
  a release), then `theorize lessons sources` and `theorize lessons update`.

Updating brings new lessons and keeps the lessons you've started exactly as you left them.
**Reset exercise** puts an exercise back as the latest version has it.

Lesson cells can run Python on your computer, so only add courses from people you trust.
Theorize says when a course has Python cells, and asks before installing it.

Courses you add work like the built-in ones: progress, hints, solutions and **Quiz me**.
To write your own, start with [Write your first course](first-course.md).

