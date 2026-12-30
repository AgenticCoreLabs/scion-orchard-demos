---
phase: question
after: [connect]
accountable: lead
needs-checked: [permission to look]
output: one question about one app, and a note that says why we may look inside it
done-when: a person has written down the app, the question and the permission
---

# Question

## ask
- builder: [[lead]]
- does: names one app by its full path, and asks one question about it
- done when: another person could say whether the question was answered

## permission
- builder: [[lead]]
- after: [[ask]]
- does: writes down why we may look inside this app, and whether we may also run it
- done when: the reason fits what "permission to look" means here
