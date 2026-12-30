---
phase: build
after: [prove]
accountable: lead
needs-checked: [own version]
output: an own version that was compared with the original, and the saved evidence
done-when: the comparison is done, and the evidence can be opened again tomorrow
---

# Build

If the question only asks for an explanation, the maker writes the explanation here instead of code.

## make
- actor: [[maker]]
- builder: [[lead]]
- does: writes an own version from the findings, and marks what is a design choice
- done when: it runs, and each rule in it points to a finding

## compare
- actor: [[checker]]
- builder: [[lead]]
- after: [[make]]
- does: gives the original and the own version the same input and compares the results
- done when: the number of cases and every difference are written down

Tools: `verify_reconstruction`, `compare_process_captures`, `compare_functions`, `evaluate_reconstruction_coverage`.

## save
- actor: [[scout]]
- builder: [[lead]]
- after: [[compare]]
- does: saves the evidence in one file and closes what is still open
- done when: the file is saved, and its path is in the note of this step

Tools: `export_evidence_bundle`, `close_binary`.
