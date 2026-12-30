# Skill, connector, plugin

An agent needs two things to work with REA: a **skill**, which tells it how, and a **connector**, which gives it the tools. A **plugin** is both in one package.

| Part | In REA 7.1.0 |
| --- | --- |
| Skill | `reverse-engineer-anything`: one main page and 9 guides |
| Connector | One MCP server with the name `rea`. It runs on your computer: `npx -y rea-agents@7.1.0 mcp` |
| Plugin | `rea`, for Claude Code, Codex and Cursor. It holds the skill and the connector |
| Setup | `npx rea-agents setup`, then start the AI again. It works for more AI tools than the plugin does |

## What each agent needs

Every agent gets the same connector and the main page of the skill. The guides and tools below are for its own step. We sorted them, not REA.

| Agent | Guides of the skill | Tools | Which tools |
| --- | --- | ---: | --- |
| Scout | `connection-and-recovery` | 51 | The session, packages and single files |
| Analyst | `native-and-artifacts`, `javascript-applications`, `android-applications`, `vb6-native-ocx` | 156 | Everything that reads programs, code and recordings |
| Runner | `runtime-observation`, `environments`, `desktop-build` | 70 | Everything that needs a running app, or that starts or changes something |
| Checker | `evidence-workflows` | 21 | Everything that compares and verifies |
| Maker | `evidence-workflows` | 0 | None. The maker works from the findings |
| **All** | **9 guides** | **298** | |

The tool list with the names is in [tools.md](tools.md).

## Programs behind the connector

The AI connects only to REA. REA then uses other programs, if you have them:

| For | Program |
| --- | --- |
| Programs for Windows, macOS and Linux, down to the code | Hopper, Ghidra, IDA or Kuna |
| Android apps | JADX, which needs a Java kit |
| A program while it runs | Frida. On Linux also GDB or Rizin |
| Web apps, Electron and .NET | None for reading the files |

Which one fits your computer: [targets and requirements of REA](https://github.com/morluto/rea/blob/main/docs/reference/supported-targets.md). The step `connect/check` writes down what is missing.
