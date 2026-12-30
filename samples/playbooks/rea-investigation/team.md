---
playbook: rea-investigation
---

# Team

## lead
- kind: builder
- persona: investigator
- does: connects REA, asks the question, confirms the permission, and gives the yes for every step

## scout
- kind: actor
- persona: scout
- of: [[lead]]
- does: checks that REA is ready, finds out what kind of file it is, picks the tools, and saves the evidence at the end

## analyst
- kind: actor
- persona: analyst
- of: [[lead]]
- does: follows the feature through the files and writes down what it found

## runner
- kind: actor
- persona: runner
- of: [[lead]]
- does: watches the app while it runs, only when reading cannot answer the question

## checker
- kind: actor
- persona: checker
- of: [[lead]]
- does: tries to prove the others wrong

## maker
- kind: actor
- persona: maker
- of: [[lead]]
- does: writes an own version that behaves the same
