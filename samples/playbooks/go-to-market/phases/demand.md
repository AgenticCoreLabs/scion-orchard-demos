---
phase: demand
after: [positioning]
accountable: marketing
output: a list of qualified opportunities
done-when: sales has accepted the first opportunities
---

# Demand

## campaign
- builder: [[marketing]]
- does: runs the campaign for the customer in the brief
- done when: the first replies are in

## first-call
- builder: [[sales]]
- after: [[campaign]]
- does: calls everyone who answered, with the questions in assets
- done when: each call has a note on the need, the person and the date
