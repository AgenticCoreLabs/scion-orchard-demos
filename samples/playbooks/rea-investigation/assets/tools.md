# The tools of REA 7.1.0

298 tools in 20 groups. A script read them from the source of REA and wrote this page.

- **Works on files:** for every phase.
- **Needs something that runs:** a live app, page, device or debugger. Only in the phase "run".
- **Starts or changes something:** REA's own source says that the tool can run code of the app or change a device. Only in the phase "run", after a person has read the plan. The comparison in the phase "build" follows the same rule.

Two things to know. A tool that works on files can also write its results to your disk. And this list is a guide for the agents: Scion-Orchard keeps the order and waits for the person, but it does not switch the tools of REA on or off.

| Group | Works on files | Needs something that runs | Starts or changes something |
| --- | ---: | ---: | ---: |
| One place in a program | 44 | 0 | 0 |
| Whole functions and features | 16 | 0 | 0 |
| Programs and libraries | 39 | 5 | 9 |
| Packages and single files | 38 | 0 | 0 |
| .NET programs | 9 | 0 | 0 |
| Firmware | 2 | 0 | 0 |
| UEFI firmware | 3 | 0 | 0 |
| Android code | 6 | 0 | 0 |
| Recorded packets | 2 | 0 | 0 |
| Flutter apps | 2 | 0 | 0 |
| Frida, inside a running program | 0 | 5 | 4 |
| Android resources | 2 | 0 | 0 |
| Java | 2 | 0 | 0 |
| JEB projects | 4 | 0 | 0 |
| A connected Android device | 1 | 17 | 6 |
| Web pages | 4 | 7 | 1 |
| Electron apps | 3 | 2 | 1 |
| Running JavaScript | 0 | 2 | 0 |
| Whole apps and builds | 27 | 4 | 6 |
| The session and its evidence | 24 | 0 | 1 |
| **All** | **228** | **42** | **28** |

## One place in a program

- **Works on files:** `address_name`, `address_to_file_offset`, `annotate_native_function`, `comment`, `current_address`, `current_document`, `current_procedure`, `define_native_data_types`, `derive_byte_signature`, `goto_address`, `inline_comment`, `inspect_native_data_type`, `inspect_native_instruction`, `inspect_native_load_image`, `list_bookmarks`, `list_documents`, `list_names`, `list_procedures`, `list_segments`, `list_strings`, `next_address`, `prev_address`, `procedure_address`, `procedure_assembly`, `procedure_callees`, `procedure_callers`, `procedure_info`, `procedure_pseudo_code`, `procedure_references`, `read_bytes`, `read_function_instructions`, `resolve_containing_procedure`, `resolve_native_call_targets`, `search_bytes`, `search_instructions`, `search_procedures`, `search_strings`, `set_address_name`, `set_addresses_names`, `set_bookmark`, `set_comment`, `set_inline_comment`, `unset_bookmark`, `xrefs`

## Whole functions and features

- **Works on files:** `analyze_function`, `analyze_swift_types`, `batch_decompile`, `binary_overview`, `decompile_all`, `find_xrefs_to_name`, `get_call_graph`, `get_objc_classes`, `get_objc_protocols`, `inspect_native_api`, `inspect_native_dispatch_metadata`, `inspect_procedure_hardware_instructions`, `trace_call_path`, `trace_feature`, `trace_native_ui_action`, `trace_native_values`

## Programs and libraries

- **Works on files:** `demangle_swift`, `identify_native_toolchain`, `inspect_apple_ips`, `inspect_binary_hardening`, `inspect_binary_layout`, `inspect_byte_entropy`, `inspect_devicetree`, `inspect_dwarf_units`, `inspect_elf_debug_link`, `inspect_elf_dependencies`, `inspect_elf_notes`, `inspect_elf_unwind_ranges`, `inspect_esp_nvs`, `inspect_file_strings`, `inspect_firmware_architecture_candidates`, `inspect_firmware_mmio`, `inspect_firmware_vector_table`, `inspect_kernel_build_config`, `inspect_kernel_module`, `inspect_macho`, `inspect_macho_function_starts`, `inspect_native_exports`, `inspect_native_initializers`, `inspect_pe_certificates`, `inspect_pe_imports`, `inspect_pe_load_config`, `inspect_pe_overlay`, `inspect_pe_resources`, `inspect_pe_unwind_ranges`, `inspect_plist`, `inspect_provisioning_profile`, `inspect_recorded_crash`, `inspect_signature`, `inspect_uniffi_library`, `inspect_windows_minidump`, `inspect_windows_shortcut`, `inspect_with_objdump`, `list_architectures`, `list_cutter_sessions`
- **Needs something that runs:** `gdb_session_status`, `observe_native_ui`, `rizin_debug_session_status`, `sample_windows_process`, `start_gdb_session`
- **Starts or changes something:** `capture_native_ui_scenario`, `close_gdb_session`, `close_rizin_debug_session`, `cutter_command`, `execute_rizin_command`, `gdb_console`, `observe_native_calls`, `rizin_debug_command`, `start_rizin_debug_session`

## Packages and single files

- **Works on files:** `audit_release_exposure`, `compare_wasm_interfaces`, `decode_interface_builder`, `decode_signal_recording`, `decode_solidity_abi_payload`, `extract_artifact`, `inspect_apk_signature`, `inspect_artifact`, `inspect_asset_catalog`, `inspect_baml`, `inspect_deb_package`, `inspect_desktop_application`, `inspect_erlang_beam`, `inspect_evm_interface`, `inspect_go_binary`, `inspect_gpu_code_objects`, `inspect_il2cpp_metadata`, `inspect_jvm_members`, `inspect_keyed_archive`, `inspect_labview_artifact`, `inspect_maven_gradle_metadata`, `inspect_model_artifact`, `inspect_nuget_nupkg`, `inspect_oci_image_layout`, `inspect_packet_capture`, `inspect_packet_fields`, `inspect_python_pyc`, `inspect_python_wheel`, `inspect_rust_binary`, `inspect_signal_decoders`, `inspect_sqlite_database`, `inspect_v8_code_cache`, `inspect_vsix_package`, `inspect_wasm_artifact`, `inspect_yara_matches`, `map_solidity_source`, `trace_dylib_resolution`, `verify_solidity_metadata`

## .NET programs

- **Works on files:** `compare_managed_members`, `import_managed_reconstruction`, `inspect_managed_artifact`, `inspect_managed_members`, `inspect_managed_native_boundaries`, `inventory_managed_features`, `project_managed_application_graph`, `recover_protobuf_descriptors`, `verify_managed_native_boundaries`

## Firmware

- **Works on files:** `extract_firmware`, `inspect_firmware_regions`

## UEFI firmware

- **Works on files:** `extract_uefi_firmware`, `inspect_uefi_firmware`, `inspect_uefi_nvram`

## Android code

- **Works on files:** `inspect_android_class`, `inspect_android_jni_bindings`, `inspect_android_method`, `inspect_android_package`, `search_android_classes`, `trace_android_references`

## Recorded packets

- **Works on files:** `inspect_pcap_capture`, `inspect_pcap_client`

## Flutter apps

- **Works on files:** `identify_flutter_build`, `inspect_dart_aot`

## Frida, inside a running program

- **Needs something that runs:** `frida_session_status`, `list_frida_devices`, `list_frida_processes`, `start_frida_session`, `unload_frida_script`
- **Starts or changes something:** `close_frida_session`, `instrument_with_frida`, `load_frida_script`, `resume_frida_session`

## Android resources

- **Works on files:** `decode_android_resources`, `inspect_apktool_client`

## Java

- **Works on files:** `decompile_jvm_artifact`, `inspect_jvm_decompiler`

## JEB projects

- **Works on files:** `decompile_jeb_item`, `inspect_jeb_client`, `list_jeb_units`, `open_jeb_project`

## A connected Android device

- **Works on files:** `inspect_adb_client`
- **Needs something that runs:** `capture_adb_screen`, `collect_adb_bugreport`, `inspect_adb_device`, `inspect_adb_display`, `inspect_adb_package`, `inspect_adb_window`, `list_adb_devices`, `list_adb_directory`, `list_adb_features`, `list_adb_packages`, `list_adb_processes`, `list_adb_services`, `pull_adb_file`, `pull_adb_package`, `read_adb_logcat`, `read_adb_setting`, `resolve_adb_packages`
- **Starts or changes something:** `install_adb_package`, `push_adb_file`, `start_adb_activity`, `start_adb_app`, `stop_adb_app`, `uninstall_adb_package`

## Web pages

- **Works on files:** `analyze_web_bundle`, `compare_web_captures`, `compare_web_screenshots`, `inspect_web_network_capture`
- **Needs something that runs:** `capture_web_screenshot`, `discover_webmcp_tools`, `inspect_web_event_listeners`, `inspect_web_page`, `list_browser_targets`, `observe_web_execution`, `observe_web_session`
- **Starts or changes something:** `capture_browser_scenario`

## Electron apps

- **Works on files:** `analyze_javascript_application`, `inspect_electron_fuses`, `reconcile_javascript_runtime`
- **Needs something that runs:** `inspect_electron_page`, `list_electron_targets`
- **Starts or changes something:** `capture_electron_scenario`

## Running JavaScript

- **Needs something that runs:** `list_javascript_runtime_targets`, `observe_javascript_runtime`

## Whole apps and builds

- **Works on files:** `build_reconstruction_obligation_ledger`, `compare_application_versions`, `compare_javascript_export_shapes`, `compare_source_to_bundle`, `compare_static_and_observed_endpoints`, `evaluate_reconstruction_coverage`, `export_environment_bundle`, `export_web_scripts`, `guided_workflows`, `inspect_analysis_settings`, `inspect_analysis_view`, `inspect_api_contract`, `inspect_cargo_manifest`, `inspect_evtx_archive`, `inspect_nettrace`, `inspect_playwright_trace`, `project_android_application_graph`, `project_apple_application_graph`, `project_harmony_application_graph`, `read_guidance_section`, `recover_javascript_sources`, `search_guidance`, `trace_application_feature`, `trace_javascript_semantics`, `trace_web_module_imports`, `trace_web_source_location`, `update_analysis_settings`
- **Needs something that runs:** `close_build_computer`, `mark_build_checkpoint`, `record_build_consent`, `stop_build_capture`
- **Starts or changes something:** `act_on_build_computer`, `check_build_task`, `export_build_environment`, `measure_build_task`, `start_build_capture`, `start_build_computer`

## The session and its evidence

- **Works on files:** `binary_session`, `build_call_path`, `close_binary`, `cluster_artifacts`, `compare_artifacts`, `compare_bundles`, `compare_functions`, `compare_process_captures`, `correlate_static_and_runtime`, `export_evidence_bundle`, `find_changed_behavior`, `get_evidence_bundle`, `get_navigation_context`, `import_evidence_bundle`, `inspect_address_context`, `list_unknowns`, `match_native_functions`, `open_binary`, `open_bundle_resources`, `record_unknown`, `reset_investigation`, `update_unknown`, `verify_reconstruction`, `verify_unknown_resolution`
- **Starts or changes something:** `capture_process_scenario`
