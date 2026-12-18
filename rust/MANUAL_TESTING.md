# Manual recording validation

Automated tests cover the WAV encoder, filename collision behavior, configuration/history JSON, and terminal rendering. They cannot confirm that a physical microphone works. Complete this checklist on each supported operating system before calling recording production-ready.

## Windows

1. Install Rust 1.94.1 and a working microphone. Check Windows microphone privacy settings allow desktop apps to access the microphone.
2. From `rust/`, run `cargo run --locked -- record`.
3. Confirm the screen reports a sample rate and channel count, the sample count increases, and elapsed time advances.
4. Press `p`; verify the count and elapsed time stop. Press `Space`; verify capture resumes and paused duration is excluded.
5. Press Enter, choose **Save WAV**, and confirm the displayed file exists under the configured default directory and plays in a media player.
6. Confirm `echomind history` lists that WAV file. Repeat quickly and verify the second recording receives a suffix instead of overwriting the first.
7. Start another short recording and choose **Discard**; verify no new WAV or history row appears.
8. If the queue-drop warning appears, note the microphone/device and workload. The app allows saving the partial WAV, so listen for gaps and report whether the warning should instead block saving.
9. Test no microphone permission, no default input device, device unplug/replug, disk full or unwritable output directory, and Ctrl+C/terminal restoration.

## Linux

1. Install ALSA development packages (for Debian/Ubuntu, `libasound2-dev`) and the Rust target/toolchain. CPAL requires ALSA development files even when PipeWire or PulseAudio is the active desktop server.
2. Ensure a microphone is visible to the desktop audio stack and run the same recording/save/discard checks above.
3. Test under both PipeWire and PulseAudio/ALSA setups where available. Confirm a missing ALSA development package fails at build time with documented setup instructions.

## macOS

1. Build on an actual Mac with the supported deployment target selected. Current CPAL CoreAudio notes list macOS 14.2 as the minimum; decide whether that is acceptable before release.
2. Grant microphone permission when prompted, then run the same recording/save/discard checks.
3. Test permission denial, permission recovery after changing System Settings, and terminal restoration after errors.

## Record results

For each machine, record OS/version, architecture, Rust version, microphone backend/device, command, result, and any warnings in the PR or `MIGRATION_LOG.md`. Do not infer Linux/macOS support from a Windows build or from CI compilation alone.
