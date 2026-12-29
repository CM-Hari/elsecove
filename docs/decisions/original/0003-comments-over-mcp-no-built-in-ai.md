# ADR-0003: Comments for any AI tool, and no AI of our own

**Date:** 2026-12-25
**Status:** Accepted
**Deciders:** Elsecove maintainers
**Technical story:** Point at part of a page, say what should change, and let an AI tool change the code.

Evidence marks: 🟢 tested here, 🟡 read in source code or documentation, 🔴 assumed.

## Context

The first version had its own AI panel and stored API keys. People already have an AI tool that knows their code. What it lacks is a view of the page and a way to be told "this one, bigger".

## Options

| Option | For | Against | Effort over three years |
|---|---|---|---|
| Keep the AI panel and keys | Works without another tool | Keys to protect, and every provider's changes to follow | High 🔴 |
| Send each comment to a chosen tool | Immediate | One integration per tool | High 🔴 |
| **Store comments, and let any MCP tool read them** | One way for every tool, no keys 🟢 | You have to ask your tool to look | Low 🔴 |

## Decision

Remove the panel and the keys. Comments are stored on this computer and read with four MCP tools. **Only the person can finish or delete a comment**, so a fooled AI tool cannot quietly clear the list. Chromium's own element picker does the pointing, so the page gets no click and no added code 🟢.

## Consequences

- Good: the app holds no secrets of its own.
- Good: the source file is found without a plug-in. In development builds React and Svelte give the line, and Vue gives the file 🟢 (React 19.3, Svelte 5.63 and Vue 3.5 with Vite 8.4). Next.js is untested.
- Bad: website text reaches an AI tool that can edit code. It is labelled, kept apart from the person's words and stripped of what looks like a secret. That lowers the risk and does not remove it.
- Bad: one approval covers all tools. Separate approvals are the next step.
- Bad: an AI tool running *on the server* cannot reach the browser yet. It has to run on the same computer as Elsecove.
- **To undo:** the comments are one JSON file and its pictures, and can be exported as they are.

## Links

[Security](../../../SECURITY.md)
