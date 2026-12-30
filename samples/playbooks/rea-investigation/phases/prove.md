---
phase: prove
after: [run]
accountable: lead
needs-checked: [proven]
output: a list of findings, each with its proof and what is still unknown
done-when: every part of the question is marked answered, partly answered or open
---

# Prove

## findings
- actor: [[analyst]]
- builder: [[lead]]
- does: writes each finding in the form of assets/finding.md
- done when: no sentence stands without an evidence id or the word "unknown"

Tools: `get_evidence_bundle`, `record_unknown`, `build_call_path`.

## challenge
- actor: [[checker]]
- builder: [[lead]]
- after: [[findings]]
- does: opens the evidence behind each finding and looks for another explanation
- done when: each finding is kept, made weaker or taken out, with the reason

Tools: `inspect_analysis_view`, `correlate_static_and_runtime`, `list_unknowns`, `update_unknown`.
