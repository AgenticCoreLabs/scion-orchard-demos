---
phase: look
after: [question]
accountable: lead
output: a map of the feature, with an evidence id for each place
done-when: the question is answered from the files, or it is clear what the files cannot say
---

# Look

The app is not started in this phase.

## route
- actor: [[scout]]
- builder: [[lead]]
- does: finds out what kind of file it is, writes down its SHA-256, and picks the first tool from assets/route.md
- done when: the kind of file is known from its bytes and not only from its name

Tools: `open_binary`, or the tool that assets/route.md names.

## read
- actor: [[analyst]]
- builder: [[lead]]
- after: [[route]]
- does: starts with a summary, then follows the one feature the question is about
- done when: each place that matters is written down with its evidence id

Tools: `inspect_artifact`, `analyze_javascript_application`, `analyze_function`, `trace_feature`, `inspect_analysis_view`.
