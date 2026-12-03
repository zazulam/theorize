---
title: Quizzes
summary: Test yourself on a lesson with an AI-written quiz that adapts to your answers, then review what you missed.
keywords: [quiz, test, exam, assessment, review, practice, oral exam]
related: [lessons/learning, lessons/authoring]
---
# Quizzes

When you've worked through a lesson, **Quiz me** (on the lesson's title card or in the
Lessons panel) asks your AI agent to write a quiz on it. Each quiz is new: the agent reads
the lesson and your earlier attempts, and writes 4–6 questions, mixing calculations
with fresh numbers and concept questions (multiple choice or true/false).

Theorize checks every quiz before you see it: each question's solution must pass its
check, so a quiz can't be wrong or unanswerable.

## Taking a quiz

1. Answer each question in its cell, replacing `???` (for multiple choice, a letter:
   `q2 = "b"`).
2. Nothing is marked while you work. Press **Submit**: you get your score, each question
   marked ✓ or ✗, and the solutions.
3. The agent then goes through what you missed like an oral exam: it asks how you
   thought about it, explains the idea, and asks a follow-up or two.
4. **Next quiz** writes the next round. It leans towards what you got wrong, asked from a
   different angle, and gets harder on what you got right.

Quizzes are saved in `quizzes/`, and the Lessons panel shows each lesson's best score.
You can resubmit a quiz after changing answers; each submission is recorded.

From a terminal agent (Claude Code and others), the same skill is the MCP prompt
`quiz` (in Claude Code: `/mcp__theorize__quiz`).
