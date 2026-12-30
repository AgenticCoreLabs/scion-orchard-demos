---
phase: onboarding
after: [deal]
accountable: success
output: a customer who uses the product
done-when: the customer has reached a first result
---

# Onboarding

## kickoff
- builder: [[success]]
- does: repeats the goal from the handoff note with the customer
- done when: the customer agrees on the first result

## first-result
- builder: [[success]]
- after: [[kickoff]]
- does: helps the team to its first result
- done when: the customer says the result is there
