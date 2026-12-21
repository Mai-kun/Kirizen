# Contributing to Kirizen

Bug reports, accessibility feedback, translations and focused patches are welcome.
Windows 11 x64 is the primary target. Linux x86-64 is experimental on Wayland
and X11. See the [changelog](CHANGELOG.md) for the current draft.

## Report a problem or suggest a change

For suspected vulnerabilities or unexpected exposure of private data, follow
the [security policy](SECURITY.md). Keep sensitive details out of public issues
and pull requests.

For ordinary issues, search for an existing report first. Include the Kirizen
version and package, operating system, shortest steps to reproduce, expected
result and actual result. For a feature request, describe the task you want
to complete and what gets in the way today.

Use invented content for examples. A blank desktop with a generated grid and
numbered corners can demonstrate a crop error. Leave out personal screenshots,
recordings, clipboard contents, device names, file paths, settings and raw logs.

## Send a patch

1. Keep the change focused. For a fix, reproduce the problem and add a regression
   test where possible. Explain any new dependency, its cost and license.
2. Keep core workflows offline. Preserve explicit permission for capture and
   audio. Document ownership and cleanup for native resources and unsafe code.
3. Write source and documentation in English. Update English and Russian UI
   strings together. Check keyboard navigation, focus and display scaling.
4. Use a disposable profile and synthetic inputs. Never replace a personal
   clipboard, record a personal microphone or ambient audio, or change sign-in
   behavior on a working desktop. Check saved results in an independent reader.
5. Use focused English Conventional Commits. In the pull request, explain the
   user-visible change, checks run, results and remaining gaps. Include
   comparable release measurements for changes affecting latency or idle cost.

See the [engineering guide](docs/CONTRIBUTING.md) for build and test procedures.
Keep Kirizen source under the [MIT license](LICENSE) and preserve
[third-party notices](THIRD_PARTY_NOTICES.txt).
