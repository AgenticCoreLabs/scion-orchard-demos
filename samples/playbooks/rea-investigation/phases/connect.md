---
phase: connect
accountable: lead
needs-checked: [trusted source]
output: REA is connected, and a note says which tools are ready and which are not
done-when: REA has answered a first call, and everybody knows what is missing
---

# Connect

The first time takes a while. In later runs this phase is a short check.

## install
- builder: [[lead]]
- does: installs REA with its own setup, which adds the connector and the skill of assets/parts.md, and starts the AI again
- done when: REA came from a trusted source, and its version is written down

## check
- actor: [[scout]]
- builder: [[lead]]
- after: [[install]]
- does: asks REA what is ready on this computer, and starts nothing else
- done when: the note says which tools are ready, and which program is missing for the others

Tools: `binary_session`.
