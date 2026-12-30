<!-- check: after PLAYBOOKS.md -->
# A Playbook for three teams (Rust edition)

Marketing, sales and customer success take a product from the first idea to a loyal customer. You play all three, alone, on one computer.

This is an example, not a rule for your company. Its files are in [samples/playbooks/go-to-market](../samples/playbooks/go-to-market/PLAYBOOK.md). Read the picture from left to right for the phases, and from top to bottom for the teams:

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/playbook-teams-dark.svg">
    <img src="images/playbook-teams-light.svg" alt="The go-to-market Playbook: five phases from left to right, three teams from top to bottom, and the business words that three of the phases wait for" width="880">
  </picture>
</p>

First do steps 1 to 4 of [Playbooks](https://github.com/AgenticCoreLabs/scion-orchard-rs/blob/main/docs/PLAYBOOKS.md#play-it-through), and stay in the same terminal. Put this repository beside the folder `scion-orchard-rs`. In PowerShell, write `$HOME/` where this page says `~/`.

## Play it

Take the example into the demo. It brings two more words:

```sh
cp -r ../scion-orchard-demos/samples/playbooks/go-to-market ~/orchard-demo/go-to-market
cp -r ../scion-orchard-demos/samples/playbooks/terms ~/orchard-demo/shop/terms/sales
orchard read --reason "the words of sales"
orchard playbook publish go-to-market --path ~/orchard-demo/go-to-market --reason "the first version"
```

Start a run, and try to begin with the campaign:

```sh
orchard run open go-to-market "Launch in a new market"
orchard piece open RUN-ID demand/campaign              # refused
```

```text
Refused (WAITS): phase 'demand' waits on upstream phase 'positioning' to finish first
```

So the brief comes first. It waits too, for a word:

```sh
orchard piece open RUN-ID positioning/brief            # refused
```

```text
Refused (WAITS): opening the piece "positioning/brief" waits: the phase "positioning" goes on only when these meanings are checked. "ideal customer" is NOT CHECKED; its owner owner checks it: …
```

Check the word, write the brief, and give your yes. Then the campaign opens:

```sh
orchard term certify "ideal customer" --reason "marketing and sales agreed"
orchard piece open RUN-ID positioning/brief
orchard piece check PIECE-ID
orchard judge PIECE-ID --yes --reason "one page, and clear"
orchard piece open RUN-ID demand/campaign
```

`orchard run show RUN-ID` lists the words that the phases wait for.

## Learn from it

Write down what you saw, and look at the score:

```sh
orchard run notes RUN-ID "short mails got more answers" --worked
orchard lesson add "Short mails got more answers than long ones" --run RUN-ID --playbook go-to-market --tag campaign
orchard playbook score go-to-market
```

```text
go-to-market runs: 1 total (0 closed, 0 dropped), judged yes=1 no=0
```

Then change the files and publish the next version.
