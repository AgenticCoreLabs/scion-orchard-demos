# The sample shop (Rust edition)

The sample shop, five commands, and your first answer. After that you see what an AI may do, and how a business word goes out of date.

Everything happens in one folder, `orchard-demo`, in your home folder. Delete it and nothing is left.

## Try it

You need a current stable [Rust](https://rustup.rs) and the code. This is for Linux, macOS and Git Bash. For Windows PowerShell, take [Getting started](https://github.com/AgenticCoreLabs/scion-orchard-rs/blob/main/docs/GETTING-STARTED.md): it has the same steps, and explains each one.

<!-- check: skip it needs the network -->
```sh
git clone https://github.com/AgenticCoreLabs/scion-orchard-rs
git clone https://github.com/AgenticCoreLabs/scion-orchard-demos
cd scion-orchard-rs
```

Build the program once. That takes a few minutes:

```sh
cargo build --release
```

Get the sample shop and name four places:

```sh
mkdir -p ~/orchard-demo && cp -r ../scion-orchard-demos/samples/shop ~/orchard-demo/shop
export ORCHARD_FOLDER=~/orchard-demo/shop ORCHARD_STORE=~/orchard-demo/store
export ORCHARD_KEYS=~/orchard-demo/keys ORCHARD_KEY=me
export PATH="$PWD/target/release:$PATH"
```

Then five commands:

```sh
orchard key make me                            # a demo key, still without a passphrase
orchard init --name shop --class code          # a store for the project
orchard rules set trusted=owner                # you work alone, so your changes land at once
orchard read --reason "the first version"      # the first signed change
orchard affected withTax                       # what depends on this function?
```

The last one answers:

<p align="center">
  <img src="images/see-what-it-reaches.png" alt="orchard affected withTax lists the four functions that depend on withTax, up to three links away" width="880">
</p>

*Real output. Treat it as a strong hint: the map can miss a link.*

These names live only in this terminal. In a new terminal, set them again.

## The AI asks. You decide.

<p align="center">
  <img src="images/the-ai-asks.png" alt="The AI puts its change on its own line. When it asks for main, it is held for votes. You look at the impact and bring the change to main yourself" width="880">
</p>

*Real output, with shortened ids and some lines left out. We drove the AI's key with commands. No live AI model was used.*

1. **The AI works on its own line,** with its own key and its own folder.
2. **You see what its change reaches,** before it is yours.
3. **You bring it to `main`,** signed with your key. Or you don't.

Here `main` is the main line inside Scion-Orchard. It is not your Git branch.

You work alone here, so your own yes is enough. In a team, a change by an AI also needs the yes of at least one other person.

An AI key cannot sign for you, undo your work or change the rules. If it votes, its vote does not count.

> **Lock your key.** Your key is a file, and an AI on your computer can read your files. Set a passphrase, so that the file alone is of no use. [Let an AI work](https://github.com/AgenticCoreLabs/scion-orchard-rs/blob/main/docs/USE-WITH-AI.md) sets it up with you, and lets you play all of this.

## Your business words. Checked by a person.

What is an "active customer"? Write it down once, next to the code that uses it, and its owner checks it. When the page, the table or the code changes, the check ends by itself:

<!-- check: output of GO-TO-MARKET.md -->
```text
word             owner  checked      page                      meaning
active customer  owner  out of date  terms/active-customer.md  A customer who bought something in the last 60 days.
```

The work that depends on the word waits, until its owner has looked again:

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/playbook-loop-dark.svg">
    <img src="images/playbook-loop-light.svg" alt="A person checks the word, and the step goes on. When the page, the table or the code changes, the check ends by itself and the step waits until the owner has looked again" width="700">
  </picture>
</p>

The key of an AI can read the meaning. It cannot give the check.

A whole phase can wait too. Here nobody has checked "ideal customer" yet, so the brief cannot start:

<!-- check: output of GO-TO-MARKET.md -->
```text
Refused (WAITS): opening the piece "positioning/brief" waits: the phase "positioning" goes on only when these meanings are checked. …
```

The wait for words is off until you turn it on. [Playbooks](https://github.com/AgenticCoreLabs/scion-orchard-rs/blob/main/docs/PLAYBOOKS.md#play-it-through) lets you play it through.

## Next

| You want to | Page |
| --- | --- |
| Use it on your own project | [Getting started](https://github.com/AgenticCoreLabs/scion-orchard-rs/blob/main/docs/GETTING-STARTED.md#5-use-it-on-your-own-project) |
| Let an AI work, and keep the last word | [Let an AI work](https://github.com/AgenticCoreLabs/scion-orchard-rs/blob/main/docs/USE-WITH-AI.md) |
| Write your own Playbook | [Playbooks](https://github.com/AgenticCoreLabs/scion-orchard-rs/blob/main/docs/PLAYBOOKS.md) |
| Set up a company | [For companies](https://github.com/AgenticCoreLabs/scion-orchard-rs/blob/main/docs/COMPANIES.md) |
