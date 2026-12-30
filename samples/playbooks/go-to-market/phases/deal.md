---
phase: deal
after: [demand]
accountable: sales
needs-checked: [qualified opportunity]
output: a signed order and a handoff note
done-when: the customer has signed
---

# Deal

## discovery
- builder: [[sales]]
- does: finds out what the customer must reach, and by when
- done when: the goal is written in the customer's own words

## offer
- builder: [[sales]]
- after: [[discovery]]
- does: makes the offer and answers objections
- done when: the order is signed
