# Which tool first

| The file | First tool |
| --- | --- |
| A program or library for Windows, macOS or Linux | `open_binary`, then `binary_overview` |
| A desktop app made with web code (Electron, an `.asar` file) | `analyze_javascript_application` |
| An archive or package, such as a ZIP or an installer | `open_binary`, then `inspect_artifact` |
| An Android app | `inspect_android_package` |
| A Java class or JAR | `decompile_jvm_artifact` |
| A .NET program | `inspect_managed_artifact` |
| A Go or Rust program | `inspect_go_binary` or `inspect_rust_binary` |
| A WebAssembly file | `inspect_wasm_artifact` |
| Firmware | `inspect_uefi_firmware` or `inspect_firmware_regions` |
| A SQLite database | `inspect_sqlite_database` |
| A recording of web traffic (HAR) | `inspect_web_network_capture` |
| A recording of network packets | `inspect_pcap_capture` |
| A web page that is open now | `list_browser_targets`. This belongs to the phase "run" |
| Nothing fits | `inspect_byte_entropy` and `inspect_file_strings`. Never start the file to find out |

Some tools need a program that you install yourself, such as Ghidra. `binary_session` says what is missing.
