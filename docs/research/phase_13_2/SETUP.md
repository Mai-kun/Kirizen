# Windows Setup publication gate

**Hold the Inno Setup EXE and its update route pending installed-state evidence.** This is an execution-unverified source review of the [recipe](../../../packaging/kirizen.iss) and [lifecycle harness](../../../packaging/test_setup.ps1). The source repository and portable ZIP have independent gates. Earlier [package verification](../PHASE_13_1_HISTORY.md) covered the staged inputs and outer EXE.

## Can a temporary host installation substitute?

A disposable folder alone cannot isolate this test. Even a silent per-user installation with a custom directory and no optional tasks writes the real account's uninstall registration and Start Menu links. Previous installation state can influence the selected scope, destination and tasks. Launching Settings uses the account's existing local profile because the installed copy has no portable marker. Uninstall can remove an exact matching sign-in command. An interrupted install can leave persistent state.

The existing harness also creates synthetic preferences, moves the installed recorder and its link to simulate damage, and exercises removal. Its guard requires an isolated standard account. A filtered administrator token does not meet that requirement. A new local profile would itself require authorization, would share machine state, and would not provide a rollback snapshot. Keep the development profile untouched.

**One environment decision if the prerequisite is missing.** Authorize engineering access to an existing disposable offline Windows 11 x64 snapshot for synthetic installation, temporary sign-in registration, upgrade, fault injection, uninstall and restoration, or withhold Setup. No owner functional tests are required.

## Qualification sequence for the lead

1. Follow the guest identity, private desktop, offline network and profile conditions at the top of the harness. Use a fresh snapshot with local folders, Explorer and required runtimes. Transfer only reviewed test inputs. Obtain independent manifest SHA-256 pins before transfer. Use the actual candidate and a distinct lower-version Inno test payload. Never use a private MSI as a baseline.
2. In that guest run the script with `-DisposableVm`, `-CandidateManifestSha256` and `-BaselineManifestSha256`. Add `-ExerciseStartup` only with specific guest consent. The harness expects private build manifests for 0.1.0 and 0.0.9. Its pins and local identity checks are separate from release signature verification. Preserve exit status, the final completion event and any skips. Keep raw logs private.
3. Check occupied-folder refusal, fresh installation, Settings launch, busy refusal, missing-file repair, link targets and ownership, default and custom Unicode paths, upgrade, downgrade refusal, removal and unchanged synthetic data. Compare all four installed programs, license, notices and guide against the candidate manifest. Verify the portable marker is absent.
4. Supplement the harness in separate snapshots. Cover Russian and English interactive prompts, altered shortcuts and Run values, explicit preference deletion, busy uninstall, UAC and machine scope. The deletion helper checks size and prefixes only. Test a malformed file with matching prefixes. Verify interrupted replacement and recovery after writes have begun. Compare prior and resulting payloads, launchability, registrations, links and data before restoring the snapshot.

## Update route

The installer supports a same-directory, same-scope transaction using its stable AppId. It checks the registered version and uninstaller files. Its WMI check is a point-in-time observation. The Setup mutex serializes Setup instances and cannot prevent a later application launch.

An installed update must authenticate the exact Setup asset, preserve the registered directory, scope and tasks, defer while work is active and verify the resulting installation. Test the actual updater handoff separately from direct silent Setup. The guest script alone cannot establish update coordination, interruption recovery or successful rollback. Never route an installed copy through portable replacement, silently elevate or treat an installer exit code as proof of the installed payload.
