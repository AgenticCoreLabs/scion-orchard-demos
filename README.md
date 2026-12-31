<p align="center">
  <picture>
    <source media="(max-width: 600px)" srcset="images/demos-phone.png">
    <img src="images/demos.png" width="100%" alt="Play before you use your own files. A robot hand does the steps, and a human hand signs.">
  </picture>
</p>

# Scion-Orchard demos, examples and tests

Things to play, read and copy for [Scion-Orchard](https://agenticcorelabs.github.io/scion-orchard/). The program itself is not here. It comes in two separate editions:

- [scion-orchard-js](https://github.com/AgenticCoreLabs/scion-orchard-js), the JavaScript edition
- [scion-orchard-rs](https://github.com/AgenticCoreLabs/scion-orchard-rs), the Rust edition

Choose one edition and stay with it. Some commands have another name in the other one, or are not there.

## Play a demo

Each demo is one page of commands. You type them, and the page shows what the program answers.

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="images/shop.png" width="100%" alt="The sample shop">
      <p>Five commands to your first answer. Then an AI offers a change, and you decide.</p>
      <p><b>Play:</b> <a href="javascript/DEMO.md">JavaScript</a> · <a href="rust/DEMO.md">Rust</a></p>
    </td>
    <td width="50%" valign="top">
      <img src="images/teams.png" width="100%" alt="Three teams, one Playbook">
      <p>Marketing, sales and success work in order. A step waits until a person has checked a business word.</p>
      <p><b>Play:</b> <a href="javascript/GO-TO-MARKET.md">JavaScript</a> · <a href="rust/GO-TO-MARKET.md">Rust</a></p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="images/company.png" width="100%" alt="A small company">
      <p>Teams, a closed folder, a new person, a working day, and somebody who leaves.</p>
      <p><b>Play:</b> <a href="javascript/COMPANY.md">JavaScript</a> · <a href="rust/COMPANY.md">Rust</a></p>
    </td>
    <td width="50%" valign="top">
      <img src="images/agents.png" width="100%" alt="Agents look inside an app">
      <p>Five AI places and one person do 13 steps. Each step ends with the yes of the person.</p>
      <p><b>Play:</b> <a href="javascript/LOOK-INSIDE-AN-APP.md">JavaScript</a> · <a href="rust/LOOK-INSIDE-AN-APP.md">Rust</a></p>
    </td>
  </tr>
</table>

Start with the sample shop. Everything happens in folders of your home folder that you can delete afterwards.

## Before you start

Put this repository beside the edition you chose. For the JavaScript edition:

```sh
git clone https://github.com/AgenticCoreLabs/scion-orchard-js
git clone https://github.com/AgenticCoreLabs/scion-orchard-demos
cd scion-orchard-js
```

For the Rust edition:

```sh
git clone https://github.com/AgenticCoreLabs/scion-orchard-rs
git clone https://github.com/AgenticCoreLabs/scion-orchard-demos
cd scion-orchard-rs
cargo build --release
```

The pages show the commands for Linux, macOS and Git Bash. Where Windows PowerShell needs something else, they say so or link to a page that does. Nobody has tried Scion-Orchard on macOS yet.

## Files to copy

They are plain text files. Both editions read them.

| Folder | What is in it |
| --- | --- |
| [samples/shop](samples/shop/src/prices.js) | A tiny shop of five files, with a made-up password in it |
| [samples/playbooks/go-to-market](samples/playbooks/go-to-market/PLAYBOOK.md) | A Playbook with five phases for three teams |
| [samples/playbooks/terms](samples/playbooks/terms/ideal-customer.md) | The business words of that Playbook |
| [samples/playbooks/rea-investigation](samples/playbooks/rea-investigation/PLAYBOOK.md) | A Playbook with six phases for one person and five agents |
| [samples/playbooks/terms-rea](samples/playbooks/terms-rea/proven.md) | The words of that Playbook |

They are examples, not rules. Your Playbook has your own steps, words and people.

## Trials on large projects

These were made with the JavaScript edition, on earlier builds, before the first release:

- [Kubernetes](javascript/case-studies/KUBERNETES.md), 32,119 files
- [OpenShift Origin](javascript/case-studies/ORIGIN.md), 50,578 files
- [The TypeScript compiler](javascript/case-studies/TYPESCRIPT.md), 69,907 files

## Tests

All tests of both editions are here, not in the projects. Each edition has its own. They read the program from the folder beside this one, so clone it first.

**JavaScript edition.** You need Node.js 24 or newer. In the folder of this repository:

```sh
node --test "javascript/tests/**/*.test.mjs"
```

**Rust edition.** You need a current stable Rust. The first run builds the program, which takes some minutes:

```sh
cd rust
cargo test --release
```

**The demo pages.** A test runs the commands of every demo page and compares what the page shows with what the program prints. Steps that need a second person are left out. It needs Node.js for both editions, and for Rust the built program:

```sh
EDITION=javascript node --test check/pages.test.mjs
EDITION=rust node --test check/pages.test.mjs
```

## Licence

[Apache License 2.0](LICENSE). REA, which one example is about, is a separate project by its own authors. [Where it comes from](samples/playbooks/rea-investigation/assets/SOURCE.md).

Copyright 2026 The Scion-Orchard Authors
