---
title: Write your first course
summary: A step-by-step guide to writing a course, from an empty folder to a lesson with a live view, a checked exercise, hints and a solution, then checking it and trying it as a learner.
keywords: [course, lesson, tutorial, guide, author, write, teach, exercise, getting started, create]
related: [lessons/authoring, lessons/exercise-patterns, lessons/publishing, lessons/learning]
---
# Write your first course

This guide builds a small course, **Compound interest**, with one lesson and two
exercises: one in Theorize's maths language and one in Python. It takes about twenty
minutes. By the end you'll have:

- a course the Lessons panel shows, with progress;
- a lesson with prose, maths, a slider and a plot;
- exercises that check the learner's answer as they type, without giving it away;
- a command that proves every exercise can be solved.

For the full format, see [Writing lessons](authoring.md). For more ways to check
answers, see [Exercise patterns](exercise-patterns.md).

## 1. Make a workspace

A course lives in a workspace's `courses/` folder. Any workspace works; a fresh one keeps
your course on its own, which is what you want for [publishing it](publishing.md).

```sh
theorize init interest-course
cd interest-course
mkdir -p courses/compound-interest
```

(Or in the app: **Launcher → New workspace**, then make the folders.) If you don't have
the `theorize` command, see [the command line](https://zazulam.github.io/theorize/guide/agents#the-command-line); you can
also write a course with the app alone and skip steps 6 and 7.

## 2. Describe the course

Create `courses/compound-interest/course.toml`:

```toml
title = "Compound interest"
summary = "Growth that feeds on itself: from yearly interest to e."
order = 1                      # where it sits in the Lessons panel
lessons = ["01-growth.md"]     # in teaching order
```

Add lessons to `lessons` as you write them. A lesson file not listed there isn't part of
the course.

## 3. Write the lesson's opening

Create `courses/compound-interest/01-growth.md`. A lesson is an ordinary scratchpad:
Markdown with maths and cells. Start from something the learner can see and play with:

````markdown
# Growth that feeds on itself

Put 100 in an account that pays 5% a year. After a year you have 105; after two, 5%
of 105 more, and so on. After $t$ years:

$$A(t) = 100 dot 1.05^t$$

Drag the rate and watch how much the curve bends.

```th
r = param(0.05, 0, 0.2)
A(t) = 100*(1 + r)^t
check A(0) == 100 "you start with 100"
```

::: view {of="A" kind="plot" height=260}
:::
````

What each part does:

- `param(0.05, 0, 0.2)` is a slider from 0 to 0.2, starting at 0.05.
- `A(t) = …` defines a function; the view below plots it, and it redraws as the slider
  moves.
- `check …` is a claim. Claims in the explanation show that facts are true, not just
  stated, and they're re-checked at every slider value.
- Maths between `$…$` uses Theorize's shorthand (`dot`, `^`, `sqrt(x)`); LaTeX works
  too.

## 4. Add an exercise

An exercise has four parts: the prompt, an **answer cell**, a hidden **check cell**, and
optional hints and a solution. Add this below the plot:

````markdown
::: exercise {#double title="Doubling time"}
At 5% a year, after how many years has the money doubled? Store it as `t2`
(a decimal is fine).
:::

```th {answer=double}
t2 = ???
```

```th {check=double hide=code}
check 100*1.05^t2 ~= 200 "the money has doubled at t2"
```

::: hint
Solve $1.05^t = 2$: take logarithms of both sides.
:::

::: hint
$t log(1.05) = log(2)$.
:::

::: solution
Doubling means $1.05^t = 2$, so $t = log(2) / log(1.05) approx 14.2$ years.

```th
t2 = log(2)/log(1.05)
```
:::
````

How it works:

- **The answer cell** (`answer=double`) is what the learner edits. While it still says
  `???` it doesn't run, and the exercise waits quietly as *to do*.
- **The check cell** (`check=double hide=code`) holds claims that pass exactly when the
  answer is right. `hide=code` keeps the expected answer off the screen; the learner sees
  only the claim's label. So the label says *what* is tested ("the money has doubled at
  t2"), never the value.
- `~=` compares numbers approximately: the right answer here comes from logarithms, and a
  learner might write `14.2067` or `log(2)/log(1.05)`; both pass.
- **Hints** open one at a time; **the solution** explains, then gives the answer cell's
  code in its first code block. That block is what `theorize lessons check` uses to prove
  the exercise can be solved.

## 5. A Python exercise

Lessons can mix Theorize's maths language with Python. Add a second exercise that asks
for a function:

````markdown
## Compounding more often

Paying $r/n$ interest $n$ times a year grows a little faster than paying $r$ once.

::: exercise {#compound title="Compound n times a year"}
Write `grow(principal, r, n, years)`: the balance after `years` when the rate `r` is
paid in `n` equal parts each year.
:::

```python {answer=compound}
def grow(principal, r, n, years):
    ???
```

```python {check=compound hide=code}
th.check.approx(grow(100, 0.05, 1, 1), 105, tol=1e-9, label="once a year for a year")
th.check.approx(grow(100, 0.05, 12, 10), 100*(1 + 0.05/12)**120, tol=1e-6, label="monthly for ten years")
th.check.approx(grow(250, 0.1, 4, 0), 250, tol=1e-9, label="no time, no growth")
```

::: solution
Each of the $n t$ periods multiplies the balance by $1 + r/n$.

```python
def grow(principal, r, n, years):
    return principal * (1 + r / n) ** (n * years)
```
:::
````

Several claims test one answer from different sides: a simple case, a realistic one, and
an edge case. The learner sees which labels fail, which says what's wrong without saying
what's right.

## 6. Check the course

```sh
theorize lessons check compound-interest
```

This runs every lesson twice, on copies (your files aren't touched):

- **As written:** no cell fails, every claim outside the exercises passes, and every
  exercise is waiting for its answer.
- **Solved:** each solution's code goes in its answer cell, and every exercise must turn
  done.
- **Wrong answers:** a deliberately wrong answer must not pass any exercise. This catches
  a check that doesn't actually read the answer.

Fix anything it reports and run it again. It also flags a check claim without a label,
because an unlabelled claim shows its code, which gives the answer away.

## 7. Try it as a learner

Open the workspace in the app (**Launcher → Open folder…**). The **Lessons** panel
shows *Compound interest* with its lesson. Open it, type a wrong answer and see the ✗,
then a right one and see the ✓. Try the hints. Ask your agent for a quiz with the
**Quiz me** button next to the lesson: quizzes work on your courses too.

When a lesson changes while you test it, keep your answers out of the file you'll
publish: `theorize lessons clean` removes the IDs the app writes into opened files, and
resetting an exercise puts back its `???`.

## Next

- [Exercise patterns](exercise-patterns.md): answers that are vectors, matrices,
  functions, groups, words or several values; checks that give partial feedback.
- [Publishing a course](publishing.md): share it on GitHub so anyone can add it with one
  command, and check it automatically on every change.
- [Writing lessons](authoring.md): the format in full.
