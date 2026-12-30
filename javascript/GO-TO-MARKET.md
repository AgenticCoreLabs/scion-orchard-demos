<!-- check: after PLAYBOOKS.md -->
# A Playbook for three teams (JavaScript edition)

Marketing, sales and customer success take a product from the first idea to a loyal customer. You play all three, alone, on one computer.

This is an example, not a rule for your company. Its files are in [samples/playbooks/go-to-market](../samples/playbooks/go-to-market/PLAYBOOK.md). Read the picture from left to right for the phases, and from top to bottom for the teams:

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/playbook-teams-dark.svg">
    <img src="images/playbook-teams-light.svg" alt="The go-to-market Playbook: five phases from left to right, three teams from top to bottom, and the business words that three of the phases wait for" width="880">
  </picture>
</p>

First do steps 1 to 5 of [Playbooks](https://github.com/AgenticCoreLabs/scion-orchard-js/blob/main/docs/PLAYBOOKS.md#play-it-through), and stay in the same terminal. Put this repository beside the folder `scion-orchard-js`. In PowerShell, write `$HOME/` where this page says `~/`.

## Play it

Take the example into the demo. It brings two more words:

```sh
cp -r ../scion-orchard-demos/samples/playbooks/go-to-market ~/orchard-demo/desk/go-to-market
cp -r ../scion-orchard-demos/samples/playbooks/terms ~/orchard-demo/shop/terms/sales
orchard read --reason "the words of sales"
pb read --reason "the go-to-market Playbook"
pb playbook publish go-to-market --reason "the first version"
```

Fill the places of the team. Here you play all three. In a company, each is another person:

```sh
pb teamplace fill go-to-market marketing owner --reason "I play marketing"
pb teamplace fill go-to-market sales owner --reason "I play sales"
pb teamplace fill go-to-market success owner --reason "I play success"
```

Start a run, and try to begin with the campaign:

```sh
pb item add "Launch in a new market"
pb run open go-to-market ITEM-ID --reason "our spring launch"
both piece open RUN-ID demand/campaign                 # refused
```

```text
Refused (WAITS): The phase "demand" comes after the phase "positioning", which is not done: positioning/brief (not-open). The phases are kept in their order.
```

So the brief comes first. It waits too, for a word:

```sh
both piece open RUN-ID positioning/brief               # refused
```

```text
Refused (WAITS): Opening the piece "positioning/brief" waits: the phase "positioning" goes on only when these meanings are checked. "ideal customer" is NOT CHECKED; its owner owner checks it: …
```

Check the word, write the brief, and give your yes. Then the campaign opens:

```sh
orchard term certify "ideal customer" --reason "marketing and sales agreed"
both piece open RUN-ID positioning/brief
both piece check RUN-ID positioning/brief --met
both judge RUN-ID positioning/brief --yes --reason "one page, and clear"
both piece open RUN-ID demand/campaign
```

`both run show RUN-ID` lists every phase, who leads it, and what it waits for.

## Learn from it

Write down what you saw. A lesson is shared with everybody who may read the store:

```sh
pb run notes RUN-ID "short mails got more answers" --worked
pb lesson add "Short mails got more answers than long ones" --run RUN-ID --tag campaign
pb playbook score go-to-market
```

```text
  Pieces done at the first try: 1 of 1 done (100.0%); 0 sent back.
```

Then change the files and publish the next version. A run that has started stays on the version it began with, so nobody's work changes under their hands.
