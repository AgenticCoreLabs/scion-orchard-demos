---
phase: run
after: [look]
accountable: lead
needs-checked: [safe run]
output: what the app did when it ran, or the reason why no run was needed
done-when: the run is over and cleaned up, or a person agreed that it is not needed
---

# Run

Every tool that starts an app or changes a device belongs here, and nowhere else.

## plan
- actor: [[runner]]
- builder: [[lead]]
- does: writes the plan of assets/run-plan.md, or says why no run is needed
- done when: the plan names the app, the input, what we expect, and when we stop

## watch
- actor: [[runner]]
- builder: [[lead]]
- after: [[plan]]
- does: does exactly what the plan says, then closes what it opened
- done when: the result is saved, and the cleanup is confirmed or named as unknown

Tools: `capture_process_scenario`, `capture_browser_scenario`, `inspect_web_page`, `start_frida_session`. The full list is in assets/tools.md.
