---
phase: growth
after: [onboarding]
accountable: success
needs-checked: [active customer]
output: renewals, and lessons for the next run
done-when: the customer has renewed, or we know why not
---

# Growth

## health-check
- builder: [[success]]
- does: looks at which customers became quiet, and calls them
- done when: each quiet customer has a next step

## lessons
- builder: [[marketing]]
- after: [[health-check]]
- does: asks why customers stayed or left
- done when: the lessons are written down
